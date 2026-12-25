##! One request and reply over a Unix socket that this script serves.

const socket = p"service.sock"
let listener = unix.listen_stream(socket)?
defer { unix.close_fd(listener); socket.remove() }

let client = unix.connect_stream(socket, 1s)?
unix.write_all_fd(client, b"ping")

let peer = unix.accept_stream(listener, 1s)?
print (unix.read_fd(peer, 16)?.utf8()?)
unix.close_fd(peer)
unix.close_fd(client)
