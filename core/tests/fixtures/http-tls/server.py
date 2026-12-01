import http.server
import os
from pathlib import Path
import ssl
import sys
import urllib.request

root = Path(__file__).resolve().parent
if not ssl.OPENSSL_VERSION.startswith("Rustls "):
    raise RuntimeError(f"HTTP TLS fixture requires Rustls, got {ssl.OPENSSL_VERSION}")

if sys.argv[1] == "probe":
    context = ssl.create_default_context(cafile=str(root / "ca.pem"))
    with urllib.request.urlopen(sys.argv[2], context=context, timeout=1) as response:
        if response.status != 200 or response.read() != b"http-tls fixture\n":
            raise RuntimeError("unexpected TLS fixture response")
else:
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            body = b"http-tls fixture\n"
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: object) -> None:
            pass

    server = http.server.HTTPServer(("127.0.0.1", 0), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(root / "leaf.pem", root / "leaf.key")
    server.socket = context.wrap_socket(server.socket, server_side=True)
    port_file = Path(sys.argv[1])
    temporary = port_file.with_suffix(".tmp")
    temporary.write_text(str(server.server_port))
    os.replace(temporary, port_file)
    server.serve_forever()
