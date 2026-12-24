// Local fixed-choice scorer for the pinned llama.cpp distribution. One model
// and one forward pass per pair. Document text can never become a chat template,
// a control token, a command line argument or a path.
#include "llama.h"

#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <cstdint>
#include <iomanip>
#include <iostream>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

#if defined(__APPLE__) && defined(__arm64__)
#include <dispatch/dispatch.h>
#endif

namespace {

using Tokens = std::vector<llama_token>;
constexpr int max_tokens = 256;
constexpr int suffix_budget = 7;

// Requests have exactly two length-delimited UTF-8 strings. EOF is only normal
// between requests. Keep framing independent of the model's tokenizer.
bool read_text(std::string &text) {
    std::array<unsigned char, 4> header{};
    if (!std::cin.read(reinterpret_cast<char *>(header.data()), header.size())) {
        if (std::cin.eof() && !std::cin.gcount()) return false;
        throw std::runtime_error("header");
    }
    std::uint32_t length = 0;
    for (auto byte : header) length = (length << 8) | byte;
    if (!length || length > 4096) throw std::runtime_error("length");
    text.resize(length);
    if (!std::cin.read(text.data(), length)) throw std::runtime_error("frame");
    return true;
}

struct Backend {
    Backend() {
        llama_log_set([](ggml_log_level, const char *, void *) {}, nullptr);
        llama_backend_init();
    }
    ~Backend() { llama_backend_free(); }
};

struct Batch {
    llama_batch data = llama_batch_init(2 * max_tokens, 0, 1);
    ~Batch() { llama_batch_free(data); }

    // Causal logits at position i predict token i + 1. Ask only for rows whose
    // contribution does not cancel. Each sequence starts at its own position 0.
    void add(const Tokens &text, int sequence, int prefix, int stop) {
        for (int pos = 0; pos + 1 < stop; ++pos) {
            int i = data.n_tokens++;
            data.token[i] = text[pos];
            data.pos[i] = pos;
            data.n_seq_id[i] = 1;
            data.seq_id[i][0] = sequence;
            data.logits[i] = pos + 1 >= prefix;
        }
    }
};

struct Evidence {
    double changed = 0;
    double total = 0;
};

struct Score {
    double delta;
    double token_delta;
    std::size_t a;
    std::size_t b;
    double delta_3;
};

struct Scorer {
    llama_context *context;
    const llama_vocab *vocab;
    int vocabulary_size;
    Batch batch;

    Tokens tokenize(const std::string &text) const {
        Tokens tokens(max_tokens);
        int count = llama_tokenize(vocab, text.data(), static_cast<int>(text.size()),
                                   tokens.data(), max_tokens, true, false);
        // Truncation can manufacture a preference for the shorter candidate.
        if (count < 1 || count > max_tokens) return {};
        tokens.resize(count);
        return tokens;
    }

    int threads;

    struct Row {
        const float *logits;
        llama_token target;
        double probability;
    };

    double log_probability(const float *logits, llama_token target) const noexcept {
        const double peak = *std::max_element(logits, logits + vocabulary_size);
        double sum = 0;
        for (int i = 0; i < vocabulary_size; ++i)
            sum += std::exp(logits[i] - peak);
        return logits[target] - peak - std::log(sum);
    }

    void score_rows(Row *rows, int count) const {
        struct Work {
            const Scorer *scorer;
            Row *rows;
            int count;
            int lanes;
        } work{this, rows, count, 1};
        auto score_range = [](void *data, std::size_t lane) noexcept {
            const auto &w = *static_cast<const Work *>(data);
            const int index = static_cast<int>(lane);
            const int first = w.count * index / w.lanes;
            const int end = w.count * (index + 1) / w.lanes;
            for (int i = first; i < end; ++i) {
                auto &row = w.rows[i];
                row.probability = w.scorer->log_probability(row.logits, row.target);
            }
        };
#if defined(__APPLE__) && defined(__arm64__)
        work.lanes = std::min(threads, count);
        if (work.lanes > 1) {
            dispatch_apply_f(work.lanes, DISPATCH_APPLY_AUTO, &work, score_range);
            return;
        }
#endif
        score_range(&work, 0);
    }

    static Evidence evidence(const Row *rows, int count, int changed) {
        Evidence value;
        for (int i = 0; i < count; ++i) {
            const double p = rows[i].probability;
            value.total += p;
            if (i < changed) value.changed += p;
        }
        return value;
    }

    std::optional<Score> compare(const std::string &first, const std::string &second,
                                 bool diagnose_suffix) {
        const auto x = tokenize(first);
        const auto y = tokenize(second);
        const int n = static_cast<int>(x.size()), m = static_cast<int>(y.size());
        const int common = std::min(n, m);
        int prefix = 0, suffix = 0;
        while (prefix < common && x[prefix] == y[prefix]) ++prefix;
        if (!prefix || prefix == common) return {};
        while (suffix < common - prefix && x[n - suffix - 1] == y[m - suffix - 1])
            ++suffix;
        // Both options must have actual evidence in their changed span.
        if (prefix + suffix == common) return {};
        const int cut = std::max(0, suffix - suffix_budget);
        llama_memory_clear(llama_get_memory(context), false);
        batch.data.n_tokens = 0;
        batch.add(x, 0, prefix, n - cut);
        const int offset = batch.data.n_tokens;
        batch.add(y, 1, prefix, m - cut);
        if (llama_decode(context, batch.data)) throw std::runtime_error("decode");

        // Resolve borrowed rows on the decoding thread. The synchronous scoring
        // pass finishes before any further context operation or the next pair.
        std::array<Row, 2 * max_tokens> rows;
        int count = 0;
        auto collect = [&](const Tokens &tokens, int base, int size) {
            for (int pos = prefix; pos < size - cut; ++pos) {
                const float *logits = llama_get_logits_ith(context, base + pos - 1);
                const llama_token target = tokens[pos];
                if (!logits || target < 0 || target >= vocabulary_size)
                    throw std::runtime_error("logits");
                rows[count++] = {logits, target, 0};
            }
        };
        collect(x, 0, n);
        const int split = count;
        collect(y, offset, m);
        score_rows(rows.data(), count);

        // Reduce each candidate in token order, independent of lane boundaries.
        const auto a = evidence(rows.data(), split, n - prefix - suffix);
        const auto b = evidence(rows.data() + split, count - split, m - prefix - suffix);
        const double delta = b.total - a.total;
        const double token_delta = b.changed - a.changed;
        if (!std::isfinite(delta) || !std::isfinite(token_delta)) return {};
        double delta_3 = delta;
        const int retained = suffix - cut;
        if (diagnose_suffix && retained > 3) {
            // Each candidate ends with the same number of scored suffix rows.
            // Continue its changed-span sum in the original token order.
            double a3 = a.changed, b3 = b.changed;
            for (int i = 0; i < 3; ++i) {
                a3 += rows[split - retained + i].probability;
                b3 += rows[count - retained + i].probability;
            }
            delta_3 = b3 - a3;
            if (!std::isfinite(delta_3)) return {};
        }
        return Score{delta, token_delta, x.size(), y.size(), delta_3};
    }
};

int serve(const char *path, int threads, bool diagnose_suffix) {
    Backend backend;
    auto params = llama_model_default_params();
    params.n_gpu_layers = 99;
    std::unique_ptr<llama_model, decltype(&llama_model_free)> model(
        llama_model_load_from_file(path, params), llama_model_free);
    if (!model || llama_model_has_encoder(model.get()) || !llama_model_has_decoder(model.get()))
        return 3;
    const auto *vocab = llama_model_get_vocab(model.get());
    if (!vocab || llama_vocab_n_tokens(vocab) <= 0) return 3;

    auto settings = llama_context_default_params();
    // Two isolated sequences, each with at most max_tokens - 1 input
    // positions. Keep the logical pair intact and bound the scratch space.
    settings.n_ctx = 2 * max_tokens;
    settings.n_seq_max = 2;
    settings.n_batch = 2 * max_tokens;
    settings.n_ubatch = max_tokens;
    settings.n_threads = settings.n_threads_batch = threads;
    settings.no_perf = true;
    std::unique_ptr<llama_context, decltype(&llama_free)> context(
        llama_init_from_model(model.get(), settings), llama_free);
    if (!context || !llama_get_memory(context.get())) return 4;
    Scorer scorer{context.get(), vocab, llama_vocab_n_tokens(vocab), {}, threads};

    std::string first, second;
    std::cout << std::setprecision(17);
    while (read_text(first)) {
        if (!read_text(second)) return 5;
        if (auto score = scorer.compare(first, second, diagnose_suffix)) {
            std::cout << "{\"v\":1,\"delta\":" << score->delta
                      << ",\"token_delta\":" << score->token_delta
                      << ",\"a\":" << score->a << ",\"b\":" << score->b;
            if (diagnose_suffix) std::cout << ",\"delta_3\":" << score->delta_3;
            std::cout << "}";
        } else {
            std::cout << "{\"v\":1,\"skip\":true}";
        }
        if (!(std::cout << std::endl)) return 5;
    }
    return 0;
}

} // namespace

int main(int argc, char **argv) {
    const bool diagnose_suffix = argc == 6 && std::string_view(argv[5]) == "--diagnose-suffix";
    if ((argc != 5 && !diagnose_suffix) || std::string_view(argv[1]) != "--model" ||
        std::string_view(argv[3]) != "--threads") return 2;
    int threads = 0;
    std::string_view count(argv[4]);
    auto end = count.data() + count.size();
    auto parsed = std::from_chars(count.data(), end, threads);
    if (parsed.ec != std::errc{} || parsed.ptr != end || threads < 1 || threads > 255)
        return 2;
    try {
        return serve(argv[2], threads, diagnose_suffix);
    } catch (...) {
        // This is a private wire protocol. Never echo a model path or page text.
        return 6;
    }
}
