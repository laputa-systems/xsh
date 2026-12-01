import http.server
import os
import socket
import ssl
import sys
import urllib.request
from pathlib import Path


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        body = b"http-tls fixture\n"
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: object) -> None:
        pass


class TlsServer(http.server.HTTPServer):
    def __init__(self, context: ssl.SSLContext) -> None:
        self.context = context
        super().__init__(("127.0.0.1", 0), Handler)

    def get_request(self) -> tuple[socket.socket, tuple[str, int]]:
        connection, address = self.socket.accept()
        connection.settimeout(2)
        try:
            return self.context.wrap_socket(connection, server_side=True), address
        except BaseException:
            connection.close()
            raise


def main() -> None:
    root = Path(__file__).resolve().parent
    if not ssl.OPENSSL_VERSION.startswith("Rustls "):
        raise RuntimeError(f"HTTP TLS fixture requires Rustls, got {ssl.OPENSSL_VERSION}")

    if sys.argv[1] == "probe":
        context = ssl.create_default_context(cafile=str(root / "ca.pem"))
        with urllib.request.urlopen(sys.argv[2], context=context, timeout=1) as response:
            if response.status != 200 or response.read() != b"http-tls fixture\n":
                raise RuntimeError("unexpected TLS fixture response")
        return

    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(root / "leaf.pem", root / "leaf.key")
    with TlsServer(context) as server:
        port_file = Path(sys.argv[1])
        temporary = port_file.with_suffix(".tmp")
        temporary.write_text(str(server.server_port))
        os.replace(temporary, port_file)
        server.serve_forever()


if __name__ == "__main__":
    main()
