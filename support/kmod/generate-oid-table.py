import ctypes
import json
import sys

crypto = ctypes.CDLL('libcrypto.so')
crypto.OBJ_nid2obj.argtypes = [ctypes.c_int]
crypto.OBJ_nid2obj.restype = ctypes.c_void_p
crypto.OBJ_obj2txt.argtypes = [ctypes.c_char_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_int]
crypto.OBJ_obj2txt.restype = ctypes.c_int
crypto.OBJ_txt2obj.argtypes = [ctypes.c_char_p, ctypes.c_int]
crypto.OBJ_txt2obj.restype = ctypes.c_void_p
crypto.ASN1_OBJECT_free.argtypes = [ctypes.c_void_p]
crypto.ASN1_OBJECT_free.restype = None


def text(obj: int, numeric: int) -> str | None:
    size = crypto.OBJ_obj2txt(None, 0, obj, numeric)
    if size <= 0:
        return None
    buf = ctypes.create_string_buffer(size + 1)
    if crypto.OBJ_obj2txt(buf, len(buf), obj, numeric) != size:
        raise RuntimeError('OBJ_obj2txt changed length')
    return buf.value.decode('ascii')


entries = {}
for nid in range(1, 5000):
    obj = crypto.OBJ_nid2obj(nid)
    if not obj:
        continue
    oid = text(obj, 1)
    if not oid:
        continue
    canonical = crypto.OBJ_txt2obj(oid.encode('ascii'), 1)
    if not canonical:
        raise RuntimeError(f'cannot parse {oid}')
    try:
        name = text(canonical, 0)
    finally:
        crypto.ASN1_OBJECT_free(canonical)
    if name and name != oid:
        if oid in entries and entries[oid] != name:
            raise RuntimeError(f'conflicting names for {oid}')
        entries[oid] = name

print('/* Copyright (C) 1995-1997 Eric Young (eay@cryptsoft.com). All rights reserved.')
print(' * Copyright (c) 1998-2011 The OpenSSL Project. All rights reserved.')
print(' * SPDX-License-Identifier: Apache-2.0')
print(' * Generated from AWS-LC 5.0.0-r3 OBJ_obj2txt in the released XSH test image.')
print(' */')
print('static const struct signature_oid_name signature_oid_names[] = {')
for oid, name in sorted(entries.items()):
    print(f'\t{{ {json.dumps(oid)}, {json.dumps(name)} }},')
print('};')
print(f'{len(entries)} object identifiers', file=sys.stderr)
