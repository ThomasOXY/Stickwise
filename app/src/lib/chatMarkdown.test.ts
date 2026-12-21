import { test } from "node:test";
import assert from "node:assert/strict";
import { chatMarkdown } from "./chatMarkdown.ts";

test("escapes HTML before formatting", () => {
  assert.equal(chatMarkdown('<img src=x onerror="a()"> **b**'), '<p>&lt;img src=x onerror=&quot;a()&quot;&gt; <b>b</b></p>');
});

test("lists, headings and code", () => {
  assert.equal(chatMarkdown("# Set\n- one\n- two\n\n1. a\n2. b"), '<p class="h">Set</p><ul><li>one</li><li>two</li></ul><ol><li>a</li><li>b</li></ol>');
  assert.equal(chatMarkdown("```\n<x>\n```"), "<pre>&lt;x&gt;</pre>");
  assert.equal(chatMarkdown("a\nb\n\nc `k`"), "<p>a<br>b</p><p>c <code>k</code></p>");
});

test("track ids become buttons with the track's title", () => {
  const html = chatMarkdown("Darude – Sandstorm [#12] and [#99]", (id) => (id === 12 ? "Sandstorm <live>" : undefined));
  assert.equal(html, '<p>Darude – Sandstorm <button class="trk" data-track="12">Sandstorm &lt;live&gt;</button> and <button class="trk" data-track="99">#99</button></p>');
});
