/* SPDX-License-Identifier: LGPL-2.1-or-later */

struct signature_span {
	const unsigned char *data;
	size_t len;
};

static bool signature_tlv(struct signature_span *input, unsigned char *tag,
			  struct signature_span *body, unsigned int depth)
{
	size_t len = 0, n, header;
	const unsigned char *p = input->data;

	if (depth > 64 || input->len < 2) return false;
	*tag = p[0];
	header = 2;
	if ((p[0] & 0x1f) == 0x1f) return false;
	if (p[1] == 0x80) {
		struct signature_span rest;
		if (!(p[0] & 0x20)) return false;
		rest = (struct signature_span) { p + 2, input->len - 2 };
		while (rest.len >= 2 && (rest.data[0] || rest.data[1])) {
			struct signature_span child;
			unsigned char child_tag;
			if (!signature_tlv(&rest, &child_tag, &child, depth + 1)) return false;
		}
		if (rest.len < 2) return false;
		body->data = p + 2;
		body->len = rest.data - body->data;
		n = input->len - rest.len + 2;
	} else {
		if (p[1] & 0x80) {
			n = p[1] & 0x7f;
			if (!n || n > sizeof(size_t) || n > input->len - header) return false;
			for (size_t i = 0; i < n; i++) {
				if (len > (SIZE_MAX >> 8)) return false;
				len = (len << 8) | p[header++];
			}
		} else {
			len = p[1];
		}
		if (len > input->len - header) return false;
		body->data = p + header;
		body->len = len;
		n = header + len;
	}
	input->data += n;
	input->len -= n;
	return true;
}

static bool signature_take(struct signature_span *input, unsigned char expected,
			   struct signature_span *body)
{
	unsigned char tag;
	return signature_tlv(input, &tag, body, 0) && tag == expected;
}

static bool signature_skip(struct signature_span *input, unsigned char expected)
{
	struct signature_span body;
	return signature_take(input, expected, &body);
}

static bool signature_oid_is(struct signature_span oid, const unsigned char *bytes, size_t len)
{
	return oid.len == len && !memcmp(oid.data, bytes, len);
}

struct signature_oid_name {
	const char *oid;
	const char *name;
};

#include "oid-table.inc"

static bool signature_oid_arc(struct signature_span *oid, unsigned char *digits,
			      size_t capacity, size_t *length)
{
	unsigned char byte;
	size_t len = 1;
	if (!oid->len) return false;
	digits[0] = 0;
	do {
		unsigned int carry;
		if (!oid->len) return false;
		byte = *oid->data++;
		oid->len--;
		carry = byte & 0x7f;
		for (size_t i = 0; i < len; i++) {
			carry += digits[i] * 128;
			digits[i] = carry % 10;
			carry /= 10;
		}
		while (carry) {
			if (len == capacity) return false;
			digits[len++] = carry % 10;
			carry /= 10;
		}
	} while (byte & 0x80);
	*length = len;
	return true;
}

static void signature_oid_subtract(unsigned char *digits, size_t *length, unsigned int value)
{
	for (size_t i = 0; value; i++) {
		unsigned int part = value % 10;
		value /= 10;
		if (digits[i] < part) {
			digits[i] += 10;
			value++;
		}
		digits[i] -= part;
	}
	while (*length > 1 && !digits[*length - 1]) (*length)--;
}

static char *signature_oid_text(struct signature_span oid)
{
	unsigned char *digits;
	char *out;
	size_t capacity, used = 0, len, lo, hi;
	unsigned int first;

	if (!oid.len || oid.len > (SIZE_MAX - 32) / 4) return NULL;
	capacity = oid.len * 4 + 32;
	out = malloc(capacity);
	digits = malloc(capacity);
	if (!out || !digits) goto fail;
	if (!signature_oid_arc(&oid, digits, capacity, &len)) goto fail;
	first = len > 2 || (len == 2 && digits[1] >= 8) ? 2 :
		len == 2 && digits[1] >= 4 ? 1 : 0;
	out[used++] = '0' + first;
	out[used++] = '.';
	if (first) signature_oid_subtract(digits, &len, first * 40);
	for (size_t i = len; i > 0; i--) out[used++] = '0' + digits[i - 1];
	while (oid.len) {
		if (!signature_oid_arc(&oid, digits, capacity, &len)) goto fail;
		out[used++] = '.';
		for (size_t i = len; i > 0; i--) out[used++] = '0' + digits[i - 1];
	}
	out[used] = 0;
	free(digits);
	lo = 0;
	hi = sizeof(signature_oid_names) / sizeof(signature_oid_names[0]);
	while (lo < hi) {
		size_t mid = lo + (hi - lo) / 2;
		int cmp = strcmp(out, signature_oid_names[mid].oid);
		if (!cmp) {
			free(out);
			return strdup(signature_oid_names[mid].name);
		}
		if (cmp < 0) hi = mid;
		else lo = mid + 1;
	}
	return out;
fail:
	free(digits);
	free(out);
	return NULL;
}

static bool signature_issuer(struct signature_span issuer, struct signature_span *chosen)
{
	const unsigned char cn[] = { 0x55, 0x04, 0x03 };
	bool found = false;

	while (issuer.len) {
		struct signature_span set;
		if (!signature_take(&issuer, 0x31, &set)) return false;
		while (set.len) {
			struct signature_span attr, oid, value;
			unsigned char tag;
			if (!signature_take(&set, 0x30, &attr) ||
			    !signature_take(&attr, 0x06, &oid) ||
			    !signature_tlv(&attr, &tag, &value, 0) || attr.len) return false;
			*chosen = value;
			found = true;
			if (signature_oid_is(oid, cn, sizeof(cn))) return true;
		}
	}
	if (!found) *chosen = (struct signature_span) { NULL, 0 };
	return true;
}

static bool signature_octets(unsigned char tag, struct signature_span body,
			     unsigned char *out, size_t *len, unsigned int depth)
{
	if (depth > 64) return false;
	if (tag == 0x04) {
		if (body.len > SIZE_MAX - *len) return false;
		if (out) memcpy(out + *len, body.data, body.len);
		*len += body.len;
		return true;
	}
	if (tag != 0x24) return false;
	while (body.len) {
		struct signature_span child;
		unsigned char child_tag;
		if (!signature_tlv(&body, &child_tag, &child, depth + 1) ||
		    !signature_octets(child_tag, child, out, len, depth + 1)) return false;
	}
	return true;
}

struct signature_metadata_private {
	unsigned char *key_id;
	unsigned char *signature;
	char *hash_algo;
};

static void signature_metadata_free(void *info)
{
	struct kmod_signature_info *si = info;
	struct signature_metadata_private *priv = si->private;
	free(priv->key_id);
	free(priv->signature);
	free(priv->hash_algo);
	free(priv);
	si->private = NULL;
}

static bool fill_pkcs7(const char *mem, off_t size, const struct module_signature *modsig,
		       size_t sig_len, struct kmod_signature_info *sig_info)
{
	static const unsigned char signed_data_oid[] = { 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02 };
	struct signature_span input = { (const unsigned char *)mem + size - sig_len, sig_len };
	struct signature_span outer, oid, explicit, signed_data, signers, signer, issuer_serial;
	struct signature_span issuer, serial, digest, hash_oid, sig, name;
	struct signature_metadata_private *priv;
	unsigned char sig_tag;
	size_t signature_len = 0;

	if (!signature_take(&input, 0x30, &outer) ||
	    !signature_take(&outer, 0x06, &oid) ||
	    !signature_oid_is(oid, signed_data_oid, sizeof(signed_data_oid)) ||
	    !signature_take(&outer, 0xa0, &explicit) || outer.len ||
	    !signature_take(&explicit, 0x30, &signed_data) || explicit.len ||
	    !signature_skip(&signed_data, 0x02) ||
	    !signature_skip(&signed_data, 0x31) ||
	    !signature_skip(&signed_data, 0x30)) return false;
	if (signed_data.len && signed_data.data[0] == 0xa0 && !signature_skip(&signed_data, 0xa0)) return false;
	if (signed_data.len && signed_data.data[0] == 0xa1 && !signature_skip(&signed_data, 0xa1)) return false;
	if (!signature_take(&signed_data, 0x31, &signers) || signed_data.len ||
	    !signature_take(&signers, 0x30, &signer) ||
	    !signature_skip(&signer, 0x02) ||
	    !signature_take(&signer, 0x30, &issuer_serial) ||
	    !signature_take(&issuer_serial, 0x30, &issuer) ||
	    !signature_take(&issuer_serial, 0x02, &serial) || issuer_serial.len || !serial.len ||
	    !signature_issuer(issuer, &name) ||
	    !signature_take(&signer, 0x30, &digest) ||
	    !signature_take(&digest, 0x06, &hash_oid)) return false;
	if (signer.len && signer.data[0] == 0xa0 && !signature_skip(&signer, 0xa0)) return false;
	if (!signature_skip(&signer, 0x30) ||
	    !signature_tlv(&signer, &sig_tag, &sig, 0) ||
	    !signature_octets(sig_tag, sig, NULL, &signature_len, 0)) return false;
	if (signer.len && signer.data[0] == 0xa1 && !signature_skip(&signer, 0xa1)) return false;
	if (signer.len) return false;

	priv = calloc(1, sizeof(*priv));
	if (!priv) return false;
	priv->hash_algo = signature_oid_text(hash_oid);
	priv->key_id = malloc(serial.len);
	priv->signature = malloc(signature_len ? signature_len : 1);
	if (!priv->hash_algo || !priv->key_id || !priv->signature) goto fail;
	signature_len = 0;
	if (!signature_octets(sig_tag, sig, priv->signature, &signature_len, 0)) goto fail;
	if (serial.data[0] & 0x80) {
		unsigned int carry = 1;
		for (size_t i = serial.len; i > 0; i--) {
			unsigned int byte = (serial.data[i - 1] ^ 0xff) + carry;
			priv->key_id[i - 1] = byte;
			carry = byte >> 8;
		}
	} else {
		memcpy(priv->key_id, serial.data, serial.len);
	}
	while (serial.len && *priv->key_id == 0) {
		memmove(priv->key_id, priv->key_id + 1, --serial.len);
	}
	sig_info->sig = (const char *)priv->signature;
	sig_info->sig_len = signature_len;
	sig_info->key_id = (const char *)priv->key_id;
	sig_info->key_id_len = serial.len;
	if (name.data) {
		const unsigned char *nul = memchr(name.data, 0, name.len);
		sig_info->signer = (const char *)name.data;
		sig_info->signer_len = nul ? (size_t)(nul - name.data) : name.len;
	}
	sig_info->hash_algo = priv->hash_algo;
	sig_info->id_type = pkey_id_type[modsig->id_type];
	sig_info->private = priv;
	sig_info->free = signature_metadata_free;
	return true;
fail:
	free(priv->key_id);
	free(priv->signature);
	free(priv->hash_algo);
	free(priv);
	return false;
}
