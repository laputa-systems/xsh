use stdlib.html

# What Chromium 158 gives for each input as the body of a document.
test html_builds_the_tree_a_browser_builds {
  let cases = [
    ["<p>One<p>Two", "<p>One</p><p>Two</p>"],
    ["<div><p>a</div>b", "<div><p>a</p></div>b"],
    ["<b><p>1</b>2</p>3", "<b></b><p><b>1</b>2</p>3"],
    ["<a><p>X<a>Y</a>Z</p></a>", "<a></a><p><a>X</a><a>Y</a>Z</p>"],
    ["<b>1<i>2<p>3</b>4", "<b>1<i>2</i></b><i><p><b>3</b>4</p></i>"],
    ["<table><tr><td>1<td>2<tr><td>3</table>", "<table><tbody><tr><td>1</td><td>2</td></tr><tr><td>3</td></tr></tbody></table>"],
    ["<table>x<b>y<tr><td>z</table>w", "x<b>y</b><table><tbody><tr><td>z</td></tr></tbody></table><b>w</b>"],
    ["<table><a>1<td>2</td></table>", "<a>1</a><table><tbody><tr><td>2</td></tr></tbody></table>"],
    ["<select><option>1<option>2</select>", "<select><option>1</option><option>2</option></select>"],
    ["<ul><li>1<ul><li>2</ul><li>3</ul>", "<ul><li>1<ul><li>2</li></ul></li><li>3</li></ul>"],
    ["<dl><dt>a<dd>b<dt>c</dl>", "<dl><dt>a</dt><dd>b</dd><dt>c</dt></dl>"],
    ["<textarea>\n\n<b></textarea>", "<textarea>\n&lt;b&gt;</textarea>"],
    ["<pre>\n\na</pre>", "<pre>\na</pre>"],
    ["<svg><foreignObject><p>a</foreignObject><path d=1 /></svg>b", "<svg><foreignObject><p>a<path d=\"1\">b</path></p></foreignObject></svg>"],
    ["<svg><p>a", "<svg></svg><p>a</p>"],
    ["<math><mi>x</mi><annotation-xml encoding=\"text/html\"><p>a</annotation-xml></math>", "<math><mi>x</mi><annotation-xml encoding=\"text/html\"><p>a</p></annotation-xml></math>"],
    ["<svg viewbox=1><![CDATA[a<b]]></svg>", "<svg viewBox=\"1\">a&lt;b</svg>"],
    ["<a href=x class=\"y z\" x-1>t", "<a href=\"x\" class=\"y z\" x-1=\"\">t</a>"],
    ["<p a=1 A=2>", "<p a=\"1\"></p>"],
    ["a<!-- b -- c --!>d<!---->e", "a<!-- b -- c -->d<!---->e"],
    ["<br></br></p>", "<br><br><p></p>"],
    ["<h1>a<h2>b", "<h1>a</h1><h2>b</h2>"],
    ["<button>a<button>b", "<button>a</button><button>b</button>"],
    ["<nobr>a<nobr>b", "<nobr>a</nobr><nobr>b</nobr>"],
    ["<ruby>a<rt>b<rp>c</ruby>", "<ruby>a<rt>b</rt><rp>c</rp></ruby>"],
    ["<form><form>a</form>b", "<form>a</form>b"],
    ["</x>a< b<3", "a&lt; b&lt;3"],
    ["<o:p>a</o:p>", "<o:p>a</o:p>"],
    ["<p><table><td>a", "<p><table><tbody><tr><td>a</td></tr></tbody></table></p>"],
    ["<b><b><b><b><b><p>a", "<b><b><b><b><b><p>a</p></b></b></b></b></b>"],
    ["a\u{0}b<p \u{0}=\u{0}>", "ab<p \u{fffd}=\"\u{fffd}\"></p>"],
    ["\r\n<p>a\rb\r\nc", "<p>a\nb\nc</p>"],
    ["<applet><b>a</applet>b", "<applet><b>a</b></applet>b"],
    ["<plaintext><p>a", "<plaintext><p>a</plaintext>"],
    ["<image src=a>", "<img src=\"a\">"],
    ["<input type=hidden><hr>", "<input type=\"hidden\"><hr>"],
    ["<option>a<optgroup>b", "<option>a</option><optgroup>b</optgroup>"],
  ]
  for case in cases {
    let shown = html.serialize(html.parse(case[0]))
    assert shown == f"<html><head></head><body>{case[1]}</body></html>", f"{case[0]} gave {shown}"
  }
}

# What Chromium 158 gives for each input as a document.
test html_places_what_belongs_outside_the_body {
  let cases = [
    ["<!doctype html><title>a &amp; b</title><p>c", "<!DOCTYPE html><html><head><title>a &amp; b</title></head><body><p>c</p></body></html>"],
    ["<script>if (a < b) { x(\"</p>\") }</script>d", "<html><head><script>if (a < b) { x(\"</p>\") }</script></head><body>d</body></html>"],
    ["<style><!-- </style> --></style>", "<html><head><style><!-- </style> </head><body>--&gt;</body></html>"],
    ["<template><tr><td>a</template>b", "<html><head><template><tr><td>a</td></tr></template></head><body>b</body></html>"],
    ["<frameset><frame></frameset>", "<html><head></head><frameset><frame></frameset></html>"],
    ["<?pi x?>", "<?pi x?><html><head></head><body></body></html>"],
    ["<body a=1><body a=2 b=3>", "<html><head></head><body a=\"1\" b=\"3\"></body></html>"],
    ["<head></head> <!-- a --> <p>", "<html><head></head> <!-- a --> <body><p></p></body></html>"],
  ]
  for case in cases {
    let shown = html.serialize(html.parse(case[0]))
    assert shown == case[1], f"{case[0]} gave {shown}"
  }
}

test html_parses_a_fragment_in_its_context {
  let cases = [
    ["body", "<td>a</td><p>b", "a<p>b</p>"],
    ["tr", "<td>a<td>b", "<td>a</td><td>b</td>"],
    ["table", "<td>a", "<tbody><tr><td>a</td></tr></tbody>"],
    ["template", "<td>a", "<td>a</td>"],
    ["title", "<b>&amp;", "&lt;b&gt;&amp;"],
    ["script", "a<b", "a&lt;b"],
    ["svg path", "<circle/>a", "<circle></circle>a"],
  ]
  for case in cases {
    let shown = html.serialize(html.fragment(case[1], case[0]))
    assert shown == case[2], f"{case[0]} gave {shown}"
  }
  assert html.fragment("<circle/>", "svg path").nodes[1].namespace == .Svg
}

test html_describes_each_node {
  let tree = html.parse("<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.01//EN\"><!--c--><p id=x>a<b>b</b></p><svg></svg>c")
  assert !tree.quirks
  assert html.parse("<p>").quirks
  let doctype = tree.nodes[1]
  assert doctype.kind == .Doctype and doctype.name == "html" and html.attribute(doctype, "public") == "-//W3C//DTD HTML 4.01//EN"
  assert html.attribute(doctype, "system") == null
  assert tree.nodes[2].kind == .Comment and tree.nodes[2].text == "c"
  let paragraphs = html.elements(tree, ["p"])
  assert paragraphs.len() == 1
  let at = paragraphs[0]
  let paragraph = tree.nodes[at]
  assert html.attribute(paragraph, "id") == "x" and html.attribute(paragraph, "class") == null
  assert [tree.nodes[i].name for i in range(at + 1, paragraph.end)] == ["", "b", ""]
  assert paragraph.children == [at + 1, at + 2]
  assert tree.nodes[at + 2].parent == at
  assert html.text(tree, at) == "ab" and html.text(tree) == "abc"
  assert html.serialize(tree, at) == "<p id=\"x\">a<b>b</b></p>"
  assert html.elements(tree, ["b", "p"]) == [at, at + 2] and html.elements(tree, ["b"], node: at + 2).is_empty()
  assert html.elements(tree, ["svg"]).is_empty()
}

test html_selects_pinned_static_article_shapes {
  let tree = html.parse(
    "<article><h1>Post-Quantum Security Roadmap</h1><ul class='author-list'><li><a href='/author/jane/' rel='author'>Jane Smith</a></li></ul><p id=keep class='body\tretained' data-kept=yes>Keep</p><p>Drop</p><a href='#r1'>[1]</a><meta http-equiv='Accept-CH'></article>",
  )
  let paragraphs = html.select(tree, [{tag: "p", id: null, classes: [], attributes: []}])
  assert paragraphs.len() == 2

  let kept = html.select(
    tree,
    [
      {
        tag: "p",
        id: "keep",
        classes: ["retained"],
        attributes: [{name: "data-kept", operator: .Equal, value: "yes", case_insensitive: false}],
      },
    ],
  )
  assert kept.len() == 1
  assert html.matches(tree.nodes[kept[0]], [{tag: null, id: null, classes: ["body", "retained"], attributes: []}])
  assert html.select(tree, [{tag: "p", id: "keep", classes: ["missing"], attributes: []}]).is_empty()
  assert html.select(
    tree,
    [
      {
        tag: "p",
        id: "keep",
        classes: [],
        attributes: [{name: "data-kept", operator: .Equal, value: "no", case_insensitive: false}],
      },
    ],
  ).is_empty()

  let author_selector = html.Selector(
    tag: "a",
    id: null,
    classes: [],
    attributes: [
      {name: "rel", operator: .Word, value: "author", case_insensitive: false},
      {name: "href", operator: .Contains, value: "/author/", case_insensitive: false},
    ],
  )
  let article_selector = html.Selector(tag: "article", id: null, classes: [], attributes: [])
  let author = html.select(tree, [author_selector])
  assert author.len() == 1
  let articles = html.select(tree, [article_selector])
  assert (html.closest(tree, author[0], [article_selector]) ?? -1) == articles[0]
  assert html.select(tree, [author_selector, article_selector]).len() == 2
  assert html.select(tree, [{tag: "p", id: null, classes: [], attributes: []}], node: articles[0]).len() == 2

  let footnote = html.select(
    tree,
    [
      {
        tag: "a",
        id: null,
        classes: [],
        attributes: [
          {name: "href", operator: .Presence, value: "", case_insensitive: false},
          {name: "href", operator: .Prefix, value: "#", case_insensitive: false},
        ],
      },
    ],
  )
  assert footnote.len() == 1

  let language = html.select(
    tree,
    [
      {
        tag: "meta",
        id: null,
        classes: [],
        attributes: [
          {name: "http-equiv", operator: .Equal, value: "accept-ch", case_insensitive: true},
        ],
      },
    ],
  )
  assert language.len() == 1
}

test html_decodes_and_escapes_references {
  let cases = [
    ["&amp;&lt;&AMP;&copy", "&<&\u{a9}"],
    ["&notit; &notin; &no;", "\u{ac}it; \u{2209} &no;"],
    ["&#65;&#x41;&#x80;&#0;&#xD800;&#x110000;&#", "AA\u{20ac}\u{fffd}\u{fffd}\u{fffd}&#"],
    ["&NotEqualTilde;&nbsp;", "\u{2242}\u{338}\u{a0}"],
  ]
  for case in cases {
    assert html.decode(case[0]) == case[1], case[0]
  }
  let value = "<a title=\"b's\">&amp;"
  assert html.escape(value) == "&lt;a title=&quot;b's&quot;&gt;&amp;amp;"
  assert html.decode(html.escape(value)) == value
  let link = html.fragment("<a href='?a=1&copy=2&copy;&lt'>").nodes[1]
  assert html.attribute(link, "href") == "?a=1&copy=2\u{a9}<"
}

# The depth has a limit, and markup that never closes takes time in proportion to its length.
test html_survives_deep_markup {
  let tree = html.fragment("<div>".repeat(2000)?)
  assert tree.nodes.len() == 2001
  var depth = [0]
  for node in tree.nodes[1..] {
    depth += [depth[node.parent] + 1]
  }
  assert depth |> all { |level| level <= 512 }
  assert html.fragment([f"<b id={i}>" for i in range(600)].join("")).nodes.len() == 601
}
