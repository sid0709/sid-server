use super::*;

const NOW: u64 = 1_796_557_740; // Sun, 06 Dec 2026 11:49:00 +0000

fn parse(text: &str) -> Parsed {
    Parsed::parse(normalize_newlines(text.as_bytes().to_vec())).unwrap()
}

fn options<'a>(reply: Option<&'a str>, rewrite: bool) -> ForwardOptions<'a> {
    ForwardOptions {
        alias_address: "calm-otter-abc234@alias.test",
        reply_address: reply,
        rewrite_from: rewrite,
        received: "from mail.sender.example ([203.0.113.7]) by alias.test with ESMTP id x for <calm-otter-abc234@alias.test>; Sun, 06 Dec 2026 11:49:00 +0000",
        domain: "alias.test",
        now: NOW,
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn dates_are_formatted_for_headers() {
    assert_eq!(rfc2822(NOW), "Sun, 06 Dec 2026 11:49:00 +0000");
    assert_eq!(rfc2822(0), "Thu, 01 Jan 1970 00:00:00 +0000");
    assert_eq!(rfc2822(951_782_400), "Tue, 29 Feb 2000 00:00:00 +0000");
    assert_eq!(rfc2822(1_709_164_800), "Thu, 29 Feb 2024 00:00:00 +0000");
}

#[test]
fn line_endings_are_made_uniform() {
    let norm = |bytes: &[u8]| normalize_newlines(bytes.to_vec());
    assert_eq!(
        norm(b"a\nb\r\nc\rd\r\n\r\n.\n"),
        b"a\r\nb\r\nc\r\nd\r\n\r\n.\r\n"
    );
    assert_eq!(norm(b""), b"");
    assert_eq!(norm(b"clean\r\n"), b"clean\r\n");
    // The smuggling shapes all become a plain CRLF-dot-CRLF or nothing special.
    assert_eq!(norm(b"x\n.\ny"), b"x\r\n.\r\ny");
    assert_eq!(norm(b"x\r"), b"x\r\n");
}

#[test]
fn a_message_is_split_into_fields_and_a_body() {
    let parsed = parse(
        "From: Ann <ann@sender.example>\nSubject: Hi\n there\nX-Odd\nTo: a@b.example\n\nBody line\n",
    );
    let names: Vec<&str> = parsed.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["from", "subject", "to"]);
    assert_eq!(text(&parsed.fields[1].raw), "Subject: Hi\r\n there\r\n");
    assert_eq!(text(parsed.body()), "Body line\r\n");
    assert_eq!(parsed.from.as_ref().unwrap().address, "ann@sender.example");
    assert_eq!(parsed.from.as_ref().unwrap().name.as_deref(), Some("Ann"));
    assert!(Parsed::parse(b"no header at all\r\n".to_vec()).is_none());
    assert!(Parsed::parse(Vec::new()).is_none());
}

#[test]
fn the_contact_is_reply_to_before_from_and_must_be_a_plain_address() {
    let parsed = parse("From: a@x.example\nReply-To: list@x.example\n\n.\n");
    assert_eq!(parsed.contact().unwrap().address, "list@x.example");
    let parsed = parse("From: a@x.example\n\n");
    assert_eq!(parsed.contact().unwrap().address, "a@x.example");
    let parsed = parse("From: \"weird\" <not an address>\nSubject: x\n\n");
    assert!(parsed.contact().is_none());
    let parsed = parse("Subject: no from\n\n");
    assert!(parsed.contact().is_none());
}

#[test]
fn forwarding_rewrites_from_to_the_reply_address_and_adds_the_trace() {
    let parsed = parse(
        "Return-Path: <bounce@sender.example>\nReceived: from a by b\nDKIM-Signature: v=1; d=sender.example\nAuthentication-Results: x; dkim=pass\nFrom: \"Ann Sender\" <ann@sender.example>\nReply-To: ann@elsewhere.example\nTo: calm-otter-abc234@alias.test\nSubject: Hello\nDate: Sun, 06 Dec 2026 10:00:00 +0000\nMessage-ID: <1@sender.example>\nX-Sid-Alias: forged@alias.test\n\nHi!\n",
    );
    let out = text(&build_forward(
        &parsed,
        &options(Some("reply+aabbcc@alias.test"), true),
    ));
    assert!(out.starts_with(
        "X-Sid-Alias: calm-otter-abc234@alias.test\r\nReceived: from mail.sender.example"
    ));
    assert!(
        out.contains("From: \"Ann Sender (ann@sender.example)\" <reply+aabbcc@alias.test>\r\n")
    );
    assert!(out.contains("To: calm-otter-abc234@alias.test\r\nSubject: Hello\r\n"));
    for gone in [
        "Return-Path",
        "DKIM-Signature",
        "Authentication-Results",
        "Reply-To",
        "forged@alias.test",
    ] {
        assert!(!out.contains(gone), "{gone} should be gone:\n{out}");
    }
    assert!(out.contains("Received: from a by b\r\n"));
    assert!(out.ends_with("\r\n\r\nHi!\r\n"));
    // Exactly one X-Sid-Alias, and the header block is well formed.
    assert_eq!(out.matches("X-Sid-Alias").count(), 1);
}

#[test]
fn without_rewriting_the_message_keeps_its_from_and_signatures() {
    let parsed = parse(
        "DKIM-Signature: v=1; d=sender.example\nFrom: Ann <ann@sender.example>\nReply-To: r@sender.example\nSubject: Hi\n\nbody\n",
    );
    let out = text(&build_forward(&parsed, &options(None, false)));
    assert!(out.contains("DKIM-Signature: v=1; d=sender.example\r\n"));
    assert!(out.contains("From: Ann <ann@sender.example>\r\n"));
    assert!(out.contains("Reply-To: r@sender.example\r\n"));
    assert!(out.contains("X-Sid-Alias: calm-otter-abc234@alias.test\r\n"));
}

#[test]
fn with_replies_off_a_rewritten_from_keeps_replies_going_to_the_sender() {
    let parsed = parse(
        "From: Ann <ann@sender.example>\nReply-To: list@sender.example\nSubject: Hi\n\nbody\n",
    );
    let out = text(&build_forward(&parsed, &options(None, true)));
    assert!(
        out.contains("From: \"Ann (ann@sender.example)\" <calm-otter-abc234@alias.test>\r\n")
    );
    assert!(out.contains("Reply-To: list@sender.example\r\n"));
}

#[test]
fn a_missing_date_and_message_id_are_supplied_and_a_missing_from_is_added() {
    let parsed = parse("Subject: bare\n\nbody\n");
    let out = text(&build_forward(
        &parsed,
        &options(Some("reply+aa@alias.test"), true),
    ));
    assert!(out.contains("From: \"unknown sender\" <reply+aa@alias.test>\r\n"));
    assert!(out.contains("Date: Sun, 06 Dec 2026 11:49:00 +0000\r\n"));
    assert!(out.contains("@alias.test>\r\n\r\nbody"));
    assert!(out.contains("Message-ID: <"));
}

#[test]
fn a_display_name_cannot_add_headers_or_break_out_of_its_quotes() {
    let mut parsed = parse("Subject: x\n\nb\n");
    parsed.from = Some(Mailbox {
        name: Some("Evil\r\nBcc: victim@x.example\" <x@y.example>".into()),
        address: "e@evil.example".into(),
    });
    let out = text(&build_forward(
        &parsed,
        &options(Some("reply+aa@alias.test"), true),
    ));
    assert_eq!(out.matches("Bcc:").count(), 1, "{out}");
    let from_line = out.lines().find(|line| line.starts_with("From:")).unwrap();
    assert!(
        from_line.contains("Evil Bcc: victim@x.example x@y.example (e@evil.example)"),
        "{from_line}"
    );
    assert!(!out.contains("\r\nBcc:"));
    assert_eq!(sanitize_display("a\tb\u{0}c  d", 10), "a b c d");
    assert_eq!(sanitize_display(&"x".repeat(200), 80).len(), 80);
}

#[test]
fn non_ascii_names_become_encoded_words_that_fit_the_line_limit() {
    let parsed = parse("From: =?UTF-8?B?7ZmN6ri464+Z?= <hong@sender.example>\n\nb\n");
    let from = parsed.from.clone().unwrap();
    assert_eq!(from.name.as_deref(), Some("홍길동"));
    let out = text(&build_forward(
        &parsed,
        &options(Some("reply+aa@alias.test"), true),
    ));
    assert!(out.contains("From: =?UTF-8?B?"), "{out}");
    for line in out.split("\r\n") {
        assert!(line.len() <= 998);
    }
    // A long Korean name is split into several encoded words, none over 75 characters.
    let long = phrase(&"가나다라마바사".repeat(12));
    assert!(long.split("\r\n ").count() > 1);
    assert!(
        long.split("\r\n ")
            .all(|word| word.len() <= 75 && word.starts_with("=?UTF-8?B?"))
    );
}

#[test]
fn a_reply_carries_only_what_belongs_to_the_message() {
    let parsed = parse(
        "Received: from laptop.home ([192.168.1.20]) by smtp.gmail.com\nX-Mailer: Secret Client 1.0\nX-Originating-IP: [198.51.100.9]\nMessage-ID: <real@gmail.com>\nFrom: Me <me@example.org>\nTo: reply+aabbcc@alias.test\nDate: Sun, 06 Dec 2026 01:00:00 +0900\nSubject: Re: Hello\nIn-Reply-To: <1@sender.example>\nReferences: <1@sender.example>\nMIME-Version: 1.0\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: 8bit\n\nThanks!\n",
    );
    let out = text(&build_reply(
        &parsed,
        "calm-otter-abc234@alias.test",
        "ann@sender.example",
        "alias.test",
        NOW,
    ));
    assert!(out.starts_with("From: calm-otter-abc234@alias.test\r\nTo: ann@sender.example\r\nDate: Sun, 06 Dec 2026 11:49:00 +0000\r\nMessage-ID: <"));
    for kept in [
        "Subject: Re: Hello",
        "In-Reply-To: <1@sender.example>",
        "References: <1@sender.example>",
        "Content-Type: text/plain; charset=utf-8",
        "MIME-Version: 1.0",
    ] {
        assert!(out.contains(kept), "{kept}");
    }
    for gone in [
        "me@example.org",
        "gmail",
        "laptop",
        "192.168",
        "198.51.100.9",
        "Secret Client",
        "real@gmail.com",
        "+0900",
    ] {
        assert!(!out.contains(gone), "{gone} leaked:\n{out}");
    }
    assert!(out.ends_with("\r\n\r\nThanks!\r\n"));
}

#[test]
fn the_received_line_is_safe_whatever_the_client_says() {
    let line = received_line(
        "evil\r\nBcc: x@y.example",
        "203.0.113.7",
        "alias.test",
        true,
        "id1",
        "a@alias.test",
        NOW,
    );
    assert!(!line.contains('\r') && !line.contains('\n'));
    assert!(line.starts_with("from evilBcc:xy.example ([203.0.113.7]) by alias.test with ESMTPS id id1 for <a@alias.test>; Sun, 06 Dec 2026"));
    assert!(
        received_line("", "::1", "h.example", false, "i", "a@b.example", 0)
            .starts_with("from unknown ([::1]) by h.example with ESMTP")
    );
}
