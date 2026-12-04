use hickory_proto::op::{Message, MessageType};
use hickory_proto::rr::{Name, RData, Record, RecordType, rdata::A};
use std::net::{Ipv4Addr, UdpSocket};
use std::thread;
use std::time::Duration;

#[test]
fn lookup_requires_the_answer_to_match_the_request_question() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let server = socket.local_addr().unwrap().to_string();
    let timeout = Duration::from_secs(3);
    socket.set_read_timeout(Some(timeout)).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            let records = xsh_net::lookup("Cache.Test.", "A", &server, timeout).unwrap();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].value, "127.0.0.1");
            assert_eq!(records[0].ttl, 45);
            let error = xsh_net::lookup("Cache.Test.", "A", &server, timeout).unwrap_err();
            assert_eq!(error.kind, "dns-response");
        });
        let mut packet = [0; 512];
        for question in ["cache.test.", "different.test."] {
            let (size, client) = socket.recv_from(&mut packet).unwrap();
            let mut reply = Message::from_vec(&packet[..size]).unwrap();
            assert_eq!(reply.queries[0].name, Name::from_ascii("cache.test.").unwrap());
            assert_eq!(reply.queries[0].query_type, RecordType::A);
            assert!(reply.metadata.recursion_desired);
            reply.metadata.message_type = MessageType::Response;
            let name = Name::from_ascii(question).unwrap();
            reply.queries[0].name = name.clone();
            reply.answers.push(Record::from_rdata(name, 45, RData::A(A(Ipv4Addr::LOCALHOST))));
            socket.send_to(&reply.to_vec().unwrap(), client).unwrap();
        }
    });
}
