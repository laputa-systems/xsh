import os
import stat
import tempfile
from pathlib import Path

path = Path('libkmod/libkmod-signature.c')
source = path.read_text()
start = source.index('#else /* ENABLE OPENSSL */')
end = source.index('#endif /* ENABLE OPENSSL */', start)
original = source[start:end]
expected = '''#else /* ENABLE OPENSSL */

static bool fill_pkcs7(const char *mem, off_t size, const struct module_signature *modsig,
		       size_t sig_len, struct kmod_signature_info *sig_info)
{
	sig_info->hash_algo = "unknown";
	sig_info->id_type = pkey_id_type[modsig->id_type];
	return true;
}

'''
if original != expected:
    raise SystemExit('unexpected kmod signature reader')
replacement = source[:start] + '#else /* ENABLE OPENSSL */\n\n#include "signature-metadata.c"\n\n' + source[end:]
with tempfile.NamedTemporaryFile(mode='w', dir=path.parent, delete=False) as temporary:
    temporary_path = Path(temporary.name)
    try:
        temporary.write(replacement)
        temporary.flush()
        os.fchmod(temporary.fileno(), stat.S_IMODE(path.stat().st_mode))
        os.replace(temporary_path, path)
    finally:
        temporary_path.unlink(missing_ok=True)
