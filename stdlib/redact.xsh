##! Replaces secrets in text that is about to be printed, logged or saved.
##!
##! This reduces accidental exposure. It is not a security boundary: it finds only the secrets it is
##! given and text that looks like a secret, so a secret of another form, or one that was encoded,
##! split or cut, stays readable. Keep secrets out of the text where that is possible.
##!
##! It hides too much rather than too little, so its result is for people to read, not to parse.

const MARKER = "[redacted]"
# Each shape has two groups: the text before a secret, and the secret.
const SHAPES = [
  rx"(?s)()(-----BEGIN [A-Z0-9 ]*PRIVATE KEY[A-Z ]*-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY[A-Z ]*-----|\z))",
  rx"(?i)((?:ssh-(?:rsa|ed25519|dss)|ecdsa-sha2-nistp[0-9]+)\s+)([A-Za-z0-9+/=]+)",
  rx"([A-Za-z][A-Za-z0-9+.-]*://)([^\s/]*)@",
  rx"""(?i)(\bbearer\s+|authorization["']?\s*[:=]\s*["']?(?:(?:basic|bearer|token)\s+)?)(\S+)""",
  rx"()\b((?:sk|pk|gh[oprsu]|github_pat|xox[abp])[-_][A-Za-z0-9_-]{12,}|A[KS]IA[0-9A-Z]{16}|AGE-SECRET-KEY-1[0-9A-Z]+)",
  # npm, GitLab, Tailscale, Google and Cloudflare.
  rx"()\b(npm_[A-Za-z0-9]{20,}|gl(?:pat|dt|rt|rtr|cbt|ptt|ft|soat|agent|oas|imt|ffct)-[A-Za-z0-9_-]{20,}(?:\.[0-9a-z]+){0,2}|tskey-[A-Za-z0-9-]{20,}|AIza[0-9A-Za-z_-]{30,}|cf(?:ut|at|k)_[A-Za-z0-9_-]{30,})",
  # A JSON web token, signed or encrypted.
  rx"()\b(eyJ[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]*){0,3}\.[A-Za-z0-9_-]+)",
  rx"""(?i)((?:passwd|password|passphrase|secret(?:[_-]?access)?(?:[_-]?key)?|token|api[_-]?key|private[_-]?key|master[_-]?key|authorized[_-]?keys?|tskey|credentials?)["']?\s*[:=]\s*)("(?:[^"\\]|\\.)*"\S*|'[^']*'\S*|\S+)""",
]
const URL = rx"""(?u)([A-Za-z][A-Za-z0-9+.-]*://)(?:[^\s"'<>/?#]*@)?([^\s"'<>?#]*)(?:[?#][^\s"'<>]*)?"""

## The text with `[redacted]` in place of every exact occurrence of `secrets`, the user information of
## URLs, bearer and other authorization credentials, the values of assignments whose name says
## password, secret, token, key or credential, tokens with a well-known prefix, JSON web tokens, and SSH and private
## keys.
export pure text(value: Str, secrets: List[Str] = []) -> Str {
  var shown = value
  for secret in secrets |> where { . != "" } |> sort-by(desc: true) { .byte_len() } {
    shown = shown.replace(secret, with: MARKER)
  }

  let spans = collect {
    for shape in SHAPES {
      for found in shape.find(shown) {
        let groups = shape.captures(found.text)
        let start = found.start + groups[1].byte_len()
        yield {start, end: start + groups[2].byte_len()}
      }
    }
  } |> sort-by .start

  let source = bytes.from_text(shown)
  var pieces = []
  var end = 0
  for span in spans {
    pieces += [source[end..span.start] as Str, MARKER] when pieces.is_empty() or span.start > end
    end = span.end when span.end > end
  }

  pieces.join("") + source[end..] as Str
}

## The text with every URL in it reduced to its scheme, host, port and path, for reports that say where
## something came from. A secret in the path or outside a URL stays: use `text` for those.
export pure urls(value: Str) -> Str {
  URL.replace(value, with: "$1$2")
}
