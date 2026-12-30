let url = net.parse_url("../search?q=a+b#top", "https://Example.com/docs/page")?
print ${url.href}
print ${url.origin ?? "no origin"}
for {name, value} in url.params {
  print f"{name}: {value}"
}
