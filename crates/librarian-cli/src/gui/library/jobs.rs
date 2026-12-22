use super::{SAFE, Workspace, bounds, check_id, clipped, decode, page, settings};
use anyhow::{Context, Result, bail, ensure};
use librarian_native::{
    budget, export, fast,
    pipeline::selected::{Mode, Reference},
    store::{Library, sql_params},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Query {
    offset: usize,
    limit: Option<usize>,
    ids: Option<Vec<i64>>,
    status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Detail {
    job: i64,
    event_limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeQuery {
    job: i64,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Single {
    job: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewSource {
    job: i64,
    revision: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raise {
    job: i64,
    revision: String,
    authorize: bool,
    max_requests: Option<u64>,
    max_generated_tokens: Option<u64>,
    max_cost: Option<f64>,
}

fn job_row(w: &Workspace, id: i64) -> Result<Value> {
    let library = &w.library;
    let job = library.job(id).context("Job not found in this workspace")?;
    let config = library.config(id)?;
    let reference = Reference::new(library, &job, &config)?;
    let (title, class, sequence):(Option<String>,Option<String>,Option<i64>)=library.db.query_row(
        "SELECT COALESCE(json_extract(m.payload,'$.title'),json_extract(d.metadata,'$.title')),a.class,a.sequence
        FROM jobs j LEFT JOIN job_metadata m ON m.job=j.id LEFT JOIN documents d ON d.id=j.document
        LEFT JOIN accessions a ON a.job=j.id WHERE j.id=?",
        [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    let fallback = Path::new(&job.source)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&job.source);
    let mut row = serde_json::to_value(&job)?;
    if !super::reader::allowed_output(w, &job) {
        row["output"] = Value::Null;
    }
    row["title"] = json!(
        title
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    );
    row["mode"] = json!(Mode::of(&config));
    row["revision"] = json!(reference.revision);
    row["class"] = json!(class);
    row["sequence"] = json!(sequence);
    if let Some(error) = &job.error {
        row["error"] = json!(clipped(error, 4096));
    }
    Ok(row)
}

fn list(w: &Workspace, catalog: bool, params: Value) -> Result<Value> {
    let library = &w.library;
    let args: Query = decode(params)?;
    let limit = bounds(args.offset, args.limit)?;
    ensure!(
        !catalog || (args.status.is_none() && args.ids.is_none()),
        "The catalog only takes paging options"
    );
    if let Some(status) = &args.status {
        ensure!(
            matches!(
                status.as_str(),
                "queued"
                    | "running"
                    | "paused"
                    | "cancelled"
                    | "failed"
                    | "budget_exhausted"
                    | "prepared"
                    | "complete"
                    | "needs_review"
            ),
            "Unknown job status"
        );
    }
    let ids = args
        .ids
        .map(|ids| -> Result<String> {
            let mut seen = std::collections::HashSet::new();
            ensure!(
                (1..=1000).contains(&ids.len())
                    && ids
                        .iter()
                        .all(|id| check_id(*id).is_ok() && seen.insert(*id)),
                "Select 1 to 1,000 distinct job numbers"
            );
            Ok(serde_json::to_string(&ids)?)
        })
        .transpose()?;
    let tx = library.db.unchecked_transaction()?;
    let counts = {
        let mut statement = tx.prepare(
            "SELECT status,count(*) FROM jobs
             WHERE (?1 IS NULL OR id IN (SELECT value FROM json_each(?1)))
               AND (?2=0 OR status IN ('complete','needs_review')) GROUP BY status",
        )?;
        statement
            .query_map(sql_params![ids, catalog], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?
            .collect::<std::result::Result<BTreeMap<_, _>, _>>()?
    };
    let total = usize::try_from(args.status.as_ref().map_or_else(
        || counts.values().sum(),
        |status| counts.get(status).copied().unwrap_or_default(),
    ))?;
    let ids = {
        let mut statement = tx.prepare(
            "SELECT id FROM jobs WHERE (?1 IS NULL OR id IN (SELECT value FROM json_each(?1)))
             AND (?2=0 OR status IN ('complete','needs_review'))
             AND (?3 IS NULL OR status=?3) ORDER BY id DESC LIMIT ?4 OFFSET ?5",
        )?;
        statement
            .query_map(
                sql_params![ids, catalog, args.status, limit as i64, args.offset as i64],
                |r| r.get::<_, i64>(0),
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    let mut result = page(ids.into_iter().map(|id| job_row(w, id)), args.offset, total)?;
    tx.commit()?;
    if !catalog {
        result["worker_running"] = json!(library.worker_running()?);
        result["counts"] = json!(counts);
    }
    Ok(result)
}

fn detail(w: &Workspace, params: Value) -> Result<Value> {
    let args: Detail = decode(params)?;
    let id = check_id(args.job)?;
    let limit = args.event_limit.unwrap_or(30);
    ensure!(limit <= 100, "Request up to 100 events");
    let library = &w.library;
    let tx = library.db.unchecked_transaction()?;
    let job = job_row(w, id)?;
    let metadata = if job["document"].is_string() {
        Some(export::metadata(library, id)?)
    } else {
        None
    };
    let (blocks, review_blocks, has_changes): (i64, i64, bool) = tx.query_row(
        "SELECT count(*),coalesce(sum(needs_review),0),EXISTS(SELECT 1 FROM clean_ledger WHERE job=?1) FROM accepted WHERE job=?1",
        [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    let events = library
        .events(Some(id), limit)?
        .into_iter()
        .map(|(at, level, message)| json!({"at":at,"level":level,"message":clipped(&message,4096)}))
        .collect::<Vec<_>>();
    let config = library.config(id)?;
    tx.commit()?;
    let interrupted = job["status"] == "running" && !library.worker_running()?;
    Ok(
        json!({"job":job,"metadata":metadata,"settings":settings(w,&config),"interrupted":interrupted,
        "blocks":blocks,"review_blocks":review_blocks,"has_changes":has_changes,"events":events}),
    )
}

fn review_source(w: &mut Workspace, params: Value) -> Result<Value> {
    let args: ReviewSource = decode(params)?;
    let id = check_id(args.job)?;
    let library = &w.library;
    let tx = library.db.unchecked_transaction()?;
    let job = library.job(id)?;
    let config = library.config(id)?;
    ensure!(
        args.revision == Reference::new(library, &job, &config)?.revision
            && matches!(
                job.status.as_str(),
                "queued" | "paused" | "failed" | "budget_exhausted"
            ),
        "This job changed. Refresh it and review the current settings."
    );
    super::boundary::check_mode(&w.location, w.trusted, Mode::of(&config), &config)?;
    let reference = Reference::review(library, &job, &config)?;
    let source = reference.source().context("Cannot review this source")?;
    let result = json!({
        "revision":reference.revision,
        "retained":source.is_retained(),
        "blake3":source.digest(),
        "changed":reference.source_changed(library)?,
        "html":matches!(librarian_native::extract::format(Path::new(&job.source)).as_str(), "html" | "htm" | "xhtml")
    });
    tx.commit()?;
    w.approved.clear();
    w.approved.insert(id, reference);
    Ok(result)
}

fn changes(library: &Library, params: Value) -> Result<Value> {
    let args: ChangeQuery = decode(params)?;
    let limit = bounds(args.offset, args.limit)?;
    library.job(check_id(args.job)?)?;
    let report = fast::report(library, args.job)?;
    let mut result = page(
        report.items.iter().skip(args.offset).take(limit).map(Ok),
        args.offset,
        report.items.len(),
    )?;
    result["sections"] = json!(report.sections);
    result["rounds"] = json!(report.rounds);
    result["applied"] = json!(report.applied);
    result["failed"] = json!(report.failed);
    result["unconfirmed"] = json!(report.unconfirmed);
    Ok(result)
}

fn limits(library: &Library, id: i64) -> Result<Value> {
    let tx = library.db.unchecked_transaction()?;
    let state = budget::state(library, id)?;
    let amendments = budget::amendments(library, id)?;
    let explanation = if state.exhausted.is_empty() {
        "No ceiling stops the next request.".into()
    } else {
        budget::explain(&state)
    };
    tx.commit()?;
    Ok(json!({"state":state,"explanation":explanation,"amendments":amendments}))
}

fn raise(library: &Library, params: Value) -> Result<Value> {
    ensure!(
        !params
            .as_object()
            .is_some_and(|p| p.values().any(Value::is_null)),
        "Leave unchanged limits out of the request"
    );
    let args: Raise = decode(params)?;
    let id = check_id(args.job)?;
    ensure!(args.authorize, "Authorize the new ceilings first");
    ensure!(
        [args.max_requests, args.max_generated_tokens]
            .into_iter()
            .flatten()
            .all(|n| (1..=SAFE).contains(&n)),
        "Request and token ceilings must be positive safe integers"
    );
    let change = budget::Amendment {
        max_requests: args.max_requests,
        max_generated_tokens: args.max_generated_tokens,
        max_cost: args.max_cost,
    };
    budget::amend_if(library, id, &change, "in the Librarian GUI", || {
        ensure!(
            args.revision
                == Reference::new(library, &library.job(id)?, &library.config(id)?)?.revision,
            "This job changed. Refresh it before raising its limits."
        );
        Ok(())
    })?;
    limits(library, id)
}

pub(super) fn request(w: &mut Workspace, action: &str, params: Value) -> Result<Value> {
    if action == "review_source" {
        return review_source(w, params);
    }
    let library = &w.library;
    match action {
        "jobs" | "catalog" => list(w, action == "catalog", params),
        "job" => detail(w, params),
        "changes" => changes(library, params),
        "raise" => raise(library, params),
        "budget" | "pause" | "cancel" => {
            let args: Single = decode(params)?;
            let id = check_id(args.job)?;
            if action == "budget" {
                return limits(library, id);
            }
            let changed = library.control(Some(id), action)? > 0;
            Ok(json!({"changed":changed,"job":job_row(w,id)?}))
        }
        _ => bail!("Unknown job action"),
    }
}
