"""Local comparison view. Every decision binds to a specific immutable reading."""

import html


def esc(value):
    return html.escape(str(value), quote=True)


def render(doc, sha):
    items = []
    nav = []
    for p in doc["pages"]:
        n = p["number"]
        nav.append(f'<a href="#p{n}">{n}</a>')
        events = []
        if p.get("error"):
            events.append(f"<article>Read failure · {esc(p['error'])}</article>")
        if p["status"] == "uncertain":
            events.append("<article>Verify text coverage</article>")
        for w in p.get("warnings", []):
            events.append(f"<article>{esc(w.replace('_', ' '))}</article>")
        for flag in doc.get("continuity", []):
            if flag["page"] == n:
                events.append(
                    f"<article>Check continuity between pages {flag['before']} and {flag['after']}</article>"
                )
        for e in p["events"]:
            k = f"{n}.{e['word_id']}"
            ev = e.get("evidence", {})
            eligible = e["action"] == "suggest" and all(
                b["role"] in ("text", "heading")
                for b in p["blocks"]
                if e["word_id"] in b["word_ids"]
            )
            obs = ev.get("optical", [])
            optical = " / ".join(dict.fromkeys(x["text"] for x in obs)) or "Unavailable"
            verification = ev.get("verification")
            proof = ""
            if verification:
                pairs = [
                    esc(item["reader"]) + " · " + esc(item["text"] or "No reading")
                    for item in verification.get("alternatives", [])
                ]
                proof = "<p>Word checks<br>" + ("<br>".join(pairs) or "Unavailable") + "</p>"
            area = ",".join(map(str, ev.get("area", e["box"])))
            decision = (
                (
                    f'<select data-key="{k}"><option value="">Undecided</option><option value="keep">Keep original</option>'
                    f'<option value="accept">Accept {esc(e["proposed"])}</option></select>'
                )
                if eligible
                else ""
            )
            events.append(f'''<article><div class="row"><strong>{esc(e["original"])}</strong>
            <span>→</span><strong>{esc(e["proposed"])}</strong><span class="tag">{esc(e["action"])}</span></div>
            <canvas data-area="{area}" width="320" height="96"></canvas>
            <div>{esc(e["reason"].replace("_", " "))}</div>
            <details><summary>Reading evidence</summary>
            <p>C reader &nbsp; {esc(optical)}</p><p>Second reader &nbsp; {esc(ev.get("second", "Skipped"))}</p>
            {proof}<p>{esc(ev.get("unique", 0))} unique views · Word {esc(k)}</p>
            </details>{decision}</article>''')
        if "image" in p:
            picture = f'<img loading="lazy" src="{esc(p["image"])}" alt="Physical page {n}">'
        else:
            picture = "<p>Page image unavailable</p>"
        for item in p["anomalies"]:
            events.append(f"<article>{esc(item['kind'].replace('_', ' '))}</article>")
        for chart in p.get("plot_retry", {}).get("charts", []):
            points = " · ".join(
                f"{esc(point['x'])} / {esc(point['y'])}" for point in chart["points"]
            )
            events.append(
                f"<article>Alternate chart reading<p>{points}</p>Verify against the print</article>"
            )
        if not events:
            events = ["<article>No flagged readings</article>"]
        items.append(f"""<section id="p{n}"><h2>Page {n} &nbsp; <small>{esc(p["status"])}</small></h2>
        <div class="spread"><div>{picture}</div><aside>{"".join(events)}</aside></div></section>""")
    return (
        VIEW.replace("%%SHA%%", sha)
        .replace("%%PAGES%%", "".join(nav))
        .replace("%%BODY%%", "".join(items))
    )


VIEW = """<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' data: file:; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
<title>Meridian | Review</title>
<style>
*{box-sizing:border-box}html{background:#f2f0e9;color:#1b2927;font:16px system-ui,sans-serif}body{margin:0}
header{padding:15px 4vw;display:flex;align-items:center;gap:20px;background:#113d36;color:white}
h1{margin:0;font:28px Georgia,serif}header span{font-size:12px;letter-spacing:2px;text-transform:uppercase}
button,select{background:#e7f1d1;border:0;border-radius:7px;color:#153b32;font:inherit;cursor:pointer;padding:10px 13px}
button{margin-left:auto;font-size:14px}nav{display:flex;gap:10px;overflow:auto;padding:10px 4vw}
a{color:inherit}main{max-width:1340px;margin:auto;padding:0 4vw 60px}
h2{font:28px Georgia,serif}small,.tag{color:#49685a;font:13px system-ui;text-transform:uppercase;letter-spacing:.06em}
.spread{display:grid;grid-template-columns:minmax(0,1fr) minmax(300px,32%);gap:24px}
img{width:100%;box-shadow:0 2px 12px #1b282013}article{margin-bottom:12px;padding:20px;background:white;border-radius:10px}
.row{display:flex;align-items:center;gap:16px}strong{font:26px ui-monospace,monospace}.tag{margin-left:auto}
canvas{display:block;background:#faf9f6;width:100%;margin:14px 0}details{font-size:14px;margin:12px 0;color:#53605d;overflow-wrap:anywhere}
summary{cursor:pointer}select{width:100%}@media(max-width:760px){.spread{grid-template-columns:100%}header span{display:none}}
</style></head>
<body><header><h1>Meridian</h1><span>Print review</span><button id="save">Save decisions</button></header>
<nav>%%PAGES%%</nav><main>%%BODY%%</main>
<script>
for (const section of document.querySelectorAll("section")) {
 const img=section.querySelector("img");
 if(!img)continue;
 function draw(){
  for (const c of section.querySelectorAll("canvas")) {
   const [x,y,r,b]=c.dataset.area.split(",").map(Number);
   const scale=Math.min(300/(r-x),82/(b-y)),w=scale*(r-x),h=scale*(b-y);
   c.getContext("2d").drawImage(img,x,y,r-x,b-y,(320-w)/2,(96-h)/2,w,h);
  }
 }
 if(img.complete && img.naturalWidth)draw();else img.addEventListener("load",draw);
}
document.getElementById("save").onclick=function(){
 const choices=Object.fromEntries([...document.querySelectorAll("select")].filter(s=>s.value).map(s=>[s.dataset.key,s.value]));
 const blob=new Blob([JSON.stringify({document_sha256:"%%SHA%%",choices},null,2)],{type:"application/json"});
 const link=document.createElement("a");link.download="decisions.json";link.href=URL.createObjectURL(blob);link.click();
 setTimeout(()=>URL.revokeObjectURL(link.href),2000);
};
</script></body></html>"""
