// A small Markdown subset for the assistant's answers, as safe HTML: every
// character of the text is escaped first, then only these become tags:
// paragraphs, `- ` / `1. ` lists, `#` headings (bold), **bold**, `code`,
// ``` blocks, and [#id] track links (buttons the panel handles).

function esc(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function inline(s: string, title: (id: number) => string | undefined): string {
  return esc(s)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>")
    .replace(/\[#(\d{1,9})\]/g, (_, id: string) => {
      const name = title(Number(id));
      return `<button class="trk" data-track="${id}">${name ? esc(name) : "#" + id}</button>`;
    });
}

export function chatMarkdown(text: string, title: (id: number) => string | undefined = () => undefined): string {
  const out: string[] = [];
  let list: "ul" | "ol" | null = null;
  let para: string[] = [];
  let code: string[] | null = null;
  const flushPara = () => {
    if (para.length) out.push(`<p>${para.join("<br>")}</p>`);
    para = [];
  };
  const closeList = () => {
    if (list) out.push(`</${list}>`);
    list = null;
  };
  for (const line of text.split("\n")) {
    if (code) {
      if (line.trim().startsWith("```")) {
        out.push(`<pre>${esc(code.join("\n"))}</pre>`);
        code = null;
      } else code.push(line);
      continue;
    }
    if (line.trim().startsWith("```")) {
      flushPara();
      closeList();
      code = [];
      continue;
    }
    const bullet = /^\s*[-*•]\s+(.*)$/.exec(line);
    const numbered = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    const heading = /^\s*#{1,6}\s+(.*)$/.exec(line);
    if (bullet || numbered) {
      flushPara();
      const kind = bullet ? "ul" : "ol";
      if (list !== kind) {
        closeList();
        out.push(`<${kind}>`);
        list = kind;
      }
      out.push(`<li>${inline((bullet ?? numbered)![1], title)}</li>`);
    } else if (heading) {
      flushPara();
      closeList();
      out.push(`<p class="h">${inline(heading[1], title)}</p>`);
    } else if (!line.trim()) {
      flushPara();
      closeList();
    } else {
      closeList();
      para.push(inline(line, title));
    }
  }
  if (code) out.push(`<pre>${esc((code as string[]).join("\n"))}</pre>`);
  flushPara();
  closeList();
  return out.join("");
}
