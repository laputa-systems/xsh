use html

const DEFUDDLE = "5237675b5ec83508b20967d8f98f9ff5d9808884"

proc main(...argv: List[Str]) [process, fs, io, error] {
  assert argv.len() == 1, "usage: html_selection.xsh DEFUDDLE_REPO"
  let root = argv[0]
  let revision = run.capture --text git -C $root rev-parse HEAD
  assert revision.status.exited_with(0), revision.stderr
  assert revision.stdout.trim() == DEFUDDLE, f"expected Defuddle {DEFUDDLE}, got {revision.stdout.trim()}"
  let fixtures = fp"{root}/tests/upstream/defuddle/fixtures"

  let author_source = (fixtures / "content-patterns--iso-date-and-read-time.html").read_text()?
  assert "<ul class=\"author-list\"><li><a href=\"/author/jane/\">Jane Smith</a></li></ul>" in author_source
  let author_tree = html.parse(author_source)
  let author_lists = html.select(author_tree, [{tag: "ul", id: null, classes: ["author-list"], attributes: []}])
  assert author_lists.len() == 1
  let author_links = html.select(author_tree, [{tag: "a", id: null, classes: [], attributes: [{name: "href", operator: .Contains, value: "/author/", case_insensitive: false}]}], author_lists[0])
  assert author_links.len() == 1
  assert html.text(author_tree, author_links[0]) == "Jane Smith"
  print f"author-list: {author_links.len()} expected Jane Smith"

  let rel_source = (fixtures / "metadata--rel-author-in-bio-container.html").read_text()?
  assert "<address class=\"name\"><a href=\"https://example.org\" rel=\"author\">Jane Doe</a></address>" in rel_source
  let rel_tree = html.parse(rel_source)
  let rel_authors = html.select(rel_tree, [
    {tag: "a", id: null, classes: [], attributes: [{name: "rel", operator: .Word, value: "author", case_insensitive: true}]},
    {tag: "address", id: null, classes: [], attributes: [{name: "rel", operator: .Word, value: "author", case_insensitive: true}]},
  ])
  assert rel_authors.len() == 1
  assert html.text(rel_tree, rel_authors[0]) == "Jane Doe"
  print f"rel-author: {rel_authors.len()} expected Jane Doe"

  let footnote_source = (fixtures / "footnotes--child-anchor-id.html").read_text()?
  assert "href=\"#r1\"" in footnote_source and "href=\"#r5\"" in footnote_source
  let footnote_tree = html.parse(footnote_source)
  let references = html.select(footnote_tree, [{tag: "a", id: null, classes: [], attributes: [{name: "href", operator: .Prefix, value: "#r", case_insensitive: false}]}])
  let reference_ids = [html.attribute(footnote_tree.nodes[index], "href") ?? "" for index in references]
  assert reference_ids == ["#r1", "#r2", "#r3", "#r4", "#r3", "#r5"], "unexpected footnote hrefs"
  print f"footnote references: {references.len()} expected #r1,#r2,#r3,#r4,#r3,#r5"

  let texinfo_source = (fixtures / "issues--280-texinfo-footnotes.html").read_text()?
  assert "<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\">" in texinfo_source
  assert "<div class=\"chapter-level-extent\" id=\"Introduction\">" in texinfo_source
  let texinfo_tree = html.parse(texinfo_source)
  let content_types = html.select(texinfo_tree, [{tag: "meta", id: null, classes: [], attributes: [{name: "http-equiv", operator: .Equal, value: "Content-Type", case_insensitive: true}]}])
  let chapter_nodes = html.select(texinfo_tree, [{tag: "div", id: "Introduction", classes: ["chapter-level-extent"], attributes: []}])
  assert content_types.len() == 1 and html.attribute(texinfo_tree.nodes[content_types[0]], "content") == "text/html; charset=utf-8"
  assert chapter_nodes.len() == 1
  print f"texinfo selectors: {content_types.len()} meta, {chapter_nodes.len()} chapter"
}
