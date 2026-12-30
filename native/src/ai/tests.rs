use super::*;
#[test]
fn providers_have_distinct_routes() {
    for provider in PROVIDERS {
        let mut p = Profile::new(provider);
        if provider == Custom {
            p.base = "https://example.org/v1".into()
        }
        p.folder = "folder".into();
        p.model = "text".into();
        p.validate().unwrap();
        let (path, body) = p.payload("probe").unwrap();
        assert_eq!(
            body["model"],
            if provider == Yandex {
                "gpt://folder/text"
            } else {
                "text"
            }
        );
        assert_eq!(
            path,
            match provider {
                Claude => "messages",
                OpenAI | Grok => "responses",
                _ => "chat/completions",
            }
        );
        assert!(!body.to_string().contains("key"));
    }
}
#[test]
fn reject_unsafe_hosts_and_cross_catalog() {
    let mut p = Profile::new(Custom);
    for base in [
        "http://example.org/v1",
        "HTTP://localhost/v1",
        "http://localhost.example.com",
        "https://u:pw@example.org",
        "https://example.org?key=x",
        "file:///tmp/x",
        "http://127.0.0.1@evil.example",
    ] {
        p.base = base.into();
        assert!(p.validate().is_err(), "{base}");
    }
    p.base = "http://127.0.0.1:8080/v1".into();
    p.validate().unwrap();
    assert!(request(&p, "token", None).is_err());
    p.provider = OpenAI;
    assert!(p.validate().is_err());
    p = Profile::new(Yandex);
    p.folder = "one".into();
    p.model = "gpt://two/model".into();
    assert!(p.model_id().is_err());
}
#[test]
fn parses_text_not_reasoning() {
    assert_eq!(
        extract(
            Claude,
            &json!({"content":[{"type":"thinking","text":"hidden"},{"type":"text","text":"ok"}]})
        )
        .unwrap(),
        "ok"
    );
    assert_eq!(
        extract(
            Grok,
            &json!({"output":[{"type":"message","content":[{"type":"output_text","text":"ok"}]}]})
        )
        .unwrap(),
        "ok"
    );
    assert!(extract(OpenAI, &json!({"error":"secret"})).is_err());
    assert!(extract(
        DeepSeek,
        &json!({"choices":[{"message":{"reasoning_content":"hidden"}}]})
    )
    .is_err());
}
#[test]
fn ephemeral_secret_is_not_serialized() {
    let mut store = profiles::Store::default();
    let mut p = Profile::new(Giga);
    p.model = "test".into();
    let p = store.save(p, "dummy-key".into(), false).unwrap();
    assert_eq!(store.key(&p).unwrap(), "dummy-key");
    assert!(!serde_json::to_string(&store.items)
        .unwrap()
        .contains("dummy-key"));
    store.remove(&p).unwrap();
    assert!(store.items.is_empty());
    assert_eq!(store.key(&p).unwrap(), "");
}
#[test]
fn loopback_model_list_probe_and_redirect() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut p = Profile::new(Custom);
    p.model = "test".into();
    p.base = format!("http://{}/v1", server.local_addr().unwrap());
    let t = std::thread::spawn(move || {
        for i in 0..3 {
            let (mut socket, _) = server.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            let mut len = 0;
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some(size) = line.to_lowercase().strip_prefix("content-length:") {
                    len = size.trim().parse().unwrap();
                }
                assert!(!line.to_lowercase().contains("authorization:"));
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let data=match i{
                0=>{assert!(first.contains("GET /v1/models"));json!({"data":[{"id":"test"}]})}
                1=>{assert!(first.contains("POST /v1/chat/completions"));assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["messages"][0]["content"],"hello");json!({"choices":[{"message":{"content":"OK"}}]})}
                _=>{write!(socket,"HTTP/1.1 302 Found\r\nLocation: /other\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();break}
            }.to_string();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",data.len(),data).unwrap();
        }
    });
    assert!(matches!(request(&p,"",None),Ok(Response::Models(m)) if m==["test"]));
    assert!(matches!(request(&p,"",Some("hello")),Ok(Response::Text(s)) if s=="OK"));
    assert!(request(&p, "", None).is_err());
    t.join().unwrap();
}

#[test]
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn native_key_lifecycle() {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
        return;
    }
    let mut store = profiles::Store::default();
    let mut p = Profile::new(OpenAI);
    p.model = "test".into();
    let fixture = Uuid::new_v4().to_string();
    let p = store.save(p, fixture.clone(), true).unwrap();
    let mut reload = profiles::Store::default();
    reload.load().unwrap();
    let saved = reload.items.iter().find(|item| item.id == p.id).unwrap();
    assert_eq!(reload.key(saved).unwrap(), fixture);
    reload.remove(&p).unwrap();
    assert!(reload.key(&p).is_err());
}

#[test]
fn payment_is_not_overload() {
    assert!(status_message(402).contains("баланс"));
    for code in [401,402,403,429,500,503] {
        assert!(status_message(code).contains(&code.to_string()));
    }
}

#[test]
fn flash_and_empty_response_diagnostics(){
    let mut p=Profile::new(DeepSeek);
    p.model="deepseek-v4-flash".into();
    assert_eq!(p.payload("test").unwrap().1["thinking"]["type"],"disabled");
    p.provider=Router;
    assert!(p.payload("test").unwrap().1.get("thinking").is_none());
    for (reason,label) in [("length","Лимит"),("stop","рассуждение"),("content_filter","фильтром")] {
        let v=json!({"choices":[{"finish_reason":reason,"message":{"content":"","reasoning_content":"private"}}]});
        let e=extract(DeepSeek,&v).unwrap_err();
        assert!(e.contains(label)&&!e.contains("private"));
    }
}
