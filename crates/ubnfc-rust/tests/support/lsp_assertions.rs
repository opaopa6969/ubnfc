use ubnfc_generated::{editor_json::{Json, read}, lsp::*};
#[test]
fn frames_and_ids() {
    for invalid in ["Content-Length: 0\r\nContent-Length: 0\r\n\r\n", "\r\n", "Content-Length: 16777217\r\n\r\n", "Content-Length: 4\r\n\r\n{}", "Content-Length: -1\r\n\r\n"] {
        assert!(read_frame(&mut invalid.as_bytes()).is_err());
    }
    assert!(read_frame(&mut &b""[..]).unwrap().is_none());
    let request=read(r#"{"jsonrpc":"2.0","id":18446744073709551615,"method":"shutdown"}"#).unwrap();
    let mut bytes=Vec::new(); write_frame(&mut bytes,&request).unwrap();
    assert_eq!(read_frame(&mut bytes.as_slice()).unwrap(),Some(request.clone()));
    let mut server=Server::default();
    assert_eq!(server.handle(&request)[0].get("id"),request.get("id"));
    server.handle(&read(r#"{"method":"exit"}"#).unwrap()); assert_eq!(server.exit_code,Some(0));
    let mut server=Server::default(); server.handle(&read(r#"{"method":"exit"}"#).unwrap()); assert_eq!(server.exit_code,Some(1));
    assert!(server.handle(&read(r#"{"method":"unknown"}"#).unwrap()).is_empty());
    assert_eq!(server.handle(&read(r#"{"method":"unknown","id":"x"}"#).unwrap())[0].get("error").unwrap().get("code"),Some(&Json::Number("-32601".into())));
}
#[test]
fn utf16_cr_lf_crlf() {
    for (cp,line,col) in [(0,0,0),(1,0,2),(2,0,3),(3,1,0),(4,1,1),(5,2,0),(6,2,2),(7,3,0),(99,3,0)] {
        assert_eq!(position("😀\r\nx\r😀\n",cp),read(&format!(r#"{{"line":{line},"character":{col}}}"#)).unwrap());
    }
}
#[test]
fn extension_cursor_and_provider_bounds() {
    let text="😀\r\nx\r😀\n";
    for (line,col,cp) in [(0,0,0),(0,1,1),(0,2,1),(0,3,2),(0,99,3),(1,1,4),(2,1,6),(99,99,7)] {
        let p=read(&format!(r#"{{"line":{line},"character":{col}}}"#)).unwrap();
        assert_eq!(offset(text,&p),cp);
    }
    struct Bad;
    impl SignatureHelpProvider for Bad {
        fn at(&self,d:&Analysis<'_>,_:usize)->Option<Call>{Some(Call{start_cp:0,end_cp:d.text.chars().count()+1,label:"無効".into(),parameters:vec![],active_parameter:-1})}
    }
    assert_eq!(signature_help(&Bad,&Analysis::new("file:///test","😀x"),&read(r#"{"line":0,"character":1}"#).unwrap()),Json::Null);
}
