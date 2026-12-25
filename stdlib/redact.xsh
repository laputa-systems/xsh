##! Replaces secrets in text that is about to be printed, logged or saved.
##!
##! This reduces accidental exposure. It is not a security boundary: it finds only the secrets it is
##! given and text that looks like a secret, so a secret of another form, or one that was encoded,
##! split or cut, stays readable. Keep secrets out of the text where that is possible.
##!
##! It hides too much rather than too little, so its result is for people to read, not to parse.

const MARKER = "[redacted]"
const PRIVATE_KEY = rx"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY[A-Z ]*-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY[A-Z ]*-----|\z)"
const SSH_KEY = rx"(?i)(ssh-(?:rsa|ed25519|dss)|ecdsa-sha2-nistp[0-9]+)\s+[A-Za-z0-9+/=]+"
const URL_USER = rx"([A-Za-z][A-Za-z0-9+.-]*://)[^\s/]*@"
const AUTHORIZATION = rx"""(?i)(\bbearer\s+|authorization["']?\s*[:=]\s*["']?(?:(?:basic|bearer|token)\s+)?)\S+"""
const TOKEN = rx"\b(?:(?:sk|pk|gh[oprsu]|github_pat|xox[abp])[-_][A-Za-z0-9_-]{12,}|A[KS]IA[0-9A-Z]{16}|AGE-SECRET-KEY-1[0-9A-Z]+)"
const ASSIGNMENT = rx"""(?i)((?:passwd|password|passphrase|secret(?:[_-]?access)?(?:[_-]?key)?|token|api[_-]?key|private[_-]?key|master[_-]?key|authorized[_-]?keys?|tskey|credentials?)["']?\s*[:=]\s*)(?:"(?:[^"\\]|\\.)*"\S*|'[^']*'\S*|\S+)"""
const URL = rx"""(?u)([A-Za-z][A-Za-z0-9+.-]*://)(?:[^\s"'<>/?#]*@)?([^\s"'<>?#]*)(?:[?#][^\s"'<>]*)?"""

## The text with `[redacted]` in place of every exact occurrence of `secrets`, the user information of
## URLs, bearer and other authorization credentials, the values of assignments whose name says
## password, secret, token, key or credential, tokens with a well-known prefix, and SSH and private keys.
export pure text(value: Str, secrets: List[Str] = []) -> Str {
  var shown = value
  for secret in secrets |> where { . != "" } |> sort-by(desc: true) { .byte_len() } {
    shown = shown.replace(secret, with: MARKER)
  }
  shown = PRIVATE_KEY.replace(shown, with: MARKER)
  shown = SSH_KEY.replace(shown, with: f"$1 {MARKER}")
  shown = URL_USER.replace(shown, with: f"$1{MARKER}@")
  shown = AUTHORIZATION.replace(shown, with: f"$1{MARKER}")
  shown = TOKEN.replace(shown, with: MARKER)
  ASSIGNMENT.replace(shown, with: f"$1{MARKER}")
}

## The text with every URL in it reduced to its scheme, host, port and path, for reports that say where
## something came from. A secret in the path or outside a URL stays: use `text` for those.
export pure urls(value: Str) -> Str {
  URL.replace(value, with: "$1$2")
}
