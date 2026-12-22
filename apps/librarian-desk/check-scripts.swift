import Foundation
import JavaScriptCore

let context = JSContext()!
var failed = false
let samples = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
let cases = try JSONSerialization.jsonObject(with: samples)
context.evaluateScript("var window = {};")
for file in CommandLine.arguments.dropFirst(2) {
    let script = try String(contentsOfFile: file, encoding: .utf8)
    let source = JSStringCreateWithCFString(script as CFString)!
    defer { JSStringRelease(source) }
    var exception: JSValueRef?
    if !JSCheckScriptSyntax(context.jsGlobalContextRef, source, nil, 1, &exception) {
        let message = JSValue(jsValueRef: exception, in: context)
        let line = message?.objectForKeyedSubscript("line")?.toString() ?? "?"
        print("\(file):\(line): \(message?.toString() ?? "invalid JavaScript")")
        failed = true
    } else if URL(fileURLWithPath: file).lastPathComponent == "edition.js" {
        context.evaluateScript(script)
    }
}
if failed { exit(1) }
context.setObject(cases, forKeyedSubscript: "examples" as NSString)
let verified = context.evaluateScript("""
    examples.every(([text, query, expected]) => {
        const ranges = window.LibrarianEdition.findAll(text, query);
        const actual = ranges.map(([a, b]) => text.slice(a, b));
        if (JSON.stringify(expected) !== JSON.stringify(actual))
            throw new Error(JSON.stringify({text, query, expected, actual}));
        return true;
    });
    """)
if verified?.toBool() != true {
    print("Edition highlights differ from the evidence rules. \(context.exception?.toString() ?? "")")
    exit(1)
}
