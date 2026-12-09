//! Every resource call against a mock API.
mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use mailsfit::*;
use serde_json::{json, Value};
use wiremock::matchers::{body_json, body_partial_json, header, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn ok(v: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(v)
}

/// Answers `first` for the first `n` calls, then `then`.
fn sequence(n: u32, first: Value, then: Value) -> impl Fn(&Request) -> ResponseTemplate {
    let calls = AtomicU32::new(0);
    move |_: &Request| {
        if calls.fetch_add(1, Ordering::SeqCst) < n {
            ok(first.clone())
        } else {
            ok(then.clone())
        }
    }
}

#[tokio::test]
async fn verify_polls_until_done() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify"))
        .and(body_json(json!({"email": "jane@example.com", "wait": 5})))
        .and(header("idempotency-key", "idem-1"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({"id": 1842, "state": "pending"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/verify/1842"))
        .respond_with(sequence(
            1,
            json!({"id": 1842, "state": "pending"}),
            json!({"id": 1842, "state": "done", "email": "jane@example.com", "status": "deliverable", "reason": "accepted",
                   "score": 95, "suggestion": null, "catch_all": false, "mx_found": true, "smtp_code": 250,
                   "spam_trap_risk": ["typo_domain"], "future": {"x": 1}}),
        ))
        .mount(&server)
        .await;
    let opts = VerifyOptions {
        wait: Some(5),
        idempotency_key: Some("idem-1".into()),
        poll: common::fast(),
    };
    let v = common::client(&server).verify("jane@example.com", &opts).await.unwrap();
    assert!(v.is_done());
    assert_eq!(
        (v.status.as_deref(), v.score, v.smtp_code, v.mx_found),
        (Some("deliverable"), Some(95), Some(250), Some(true))
    );
    assert_eq!(v.spam_trap_risk, vec!["typo_domain"]);
}

#[tokio::test]
async fn verify_wait_timeout_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({"id": 7, "state": "pending"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ok(json!({"id": 7, "state": "pending"})))
        .mount(&server)
        .await;
    let opts = VerifyOptions {
        poll: WaitOptions {
            interval: Some(Duration::from_millis(5)),
            timeout: Some(Duration::from_millis(20)),
        },
        ..Default::default()
    };
    let err = common::client(&server).verify("a@b.co", &opts).await.unwrap_err();
    assert!(matches!(err, Error::WaitTimeout { ref id } if id == "7"), "{err:?}");
}

#[tokio::test]
async fn verify_batch_decodes_both_item_shapes() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify/batch"))
        .and(body_json(json!({"emails": ["a@b.co", "bad"]})))
        .and(header_exists("idempotency-key"))
        .respond_with(ok(json!({"pending": 1, "results": [
            {"id": 1, "state": "pending", "email": "a@b.co"},
            {"email": "bad", "error": {"code": "invalid_email", "message": "Not an address."}}
        ]})))
        .mount(&server)
        .await;
    let res = common::client(&server)
        .verify_batch(&["a@b.co".into(), "bad".into()], &Default::default())
        .await
        .unwrap();
    assert_eq!(res.pending, 1);
    assert!(matches!(&res.results[0], BatchItem::Verification(v) if v.id == 1 && !v.is_done()));
    assert!(
        matches!(&res.results[1], BatchItem::Failed { email, error } if email == "bad" && error.code == "invalid_email")
    );
}

#[tokio::test]
async fn lists_lifecycle() {
    let server = MockServer::start().await;
    let list =
        |status: &str| json!({"id": "k3v9q2mx", "status": status, "eta_seconds": null, "progress": {"deliverable": 3}});
    Mock::given(method("POST"))
        .and(path("/v1/lists"))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({"emails": ["a@b.co"], "name": "Q4"})))
        .and(header_exists("idempotency-key"))
        .respond_with(ResponseTemplate::new(202).set_body_json(list("ingesting")))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/lists"))
        .respond_with(|req: &Request| {
            let ct = req.headers.get("content-type").unwrap().to_str().unwrap().to_owned();
            let body = String::from_utf8_lossy(&req.body).into_owned();
            assert!(ct.starts_with("multipart/form-data; boundary="), "{ct}");
            assert!(
                body.contains("filename=\"leads.csv\"") && body.contains("email\na@b.co\n"),
                "{body}"
            );
            assert!(body.contains("name=\"email_column\"\r\n\r\n0\r\n"), "{body}");
            ResponseTemplate::new(202).set_body_json(json!({"id": "up123456", "status": "ingesting"}))
        })
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/lists"))
        .respond_with(ok(
            json!({"lists": [{"id": "k3v9q2mx", "status": "done", "finished_at": null}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/lists/k3v9q2mx"))
        .respond_with(sequence(1, list("processing"), list("done")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/lists/k3v9q2mx/download"))
        .and(query_param("filter", "deliverable,risky"))
        .respond_with(ResponseTemplate::new(200).set_body_string("email,mf_status\na@b.co,deliverable\n"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/lists/k3v9q2mx/monitor"))
        .respond_with(ok(
            json!({"monitor": null, "runs": [{"id": 1, "status": "done", "changed": 2}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/v1/lists/k3v9q2mx/monitor"))
        .and(body_json(json!({"interval_days": 30})))
        .respond_with(ok(json!({"monitor": {"interval_days": 30}})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/lists/k3v9q2mx/monitor"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    let c = common::client(&server);
    let lists = c.lists();
    let params = CreateListParams {
        emails: vec!["a@b.co".into()],
        name: Some("Q4".into()),
        ..Default::default()
    };
    assert_eq!(lists.create(&params).await.unwrap().status, ListStatus::Ingesting);
    let up = UploadListParams {
        file: "email\na@b.co\n".into(),
        file_name: "leads.csv".into(),
        email_column: Some("0".into()),
        ..Default::default()
    };
    assert_eq!(lists.upload(&up).await.unwrap().id, "up123456");
    assert_eq!(lists.list().await.unwrap()[0].status, ListStatus::Done);
    let done = lists.wait_until_done("k3v9q2mx", &common::fast()).await.unwrap();
    assert!(done.is_final() && done.progress.deliverable == 3 && done.eta_seconds.is_none());
    let csv = lists.download("k3v9q2mx", Some("deliverable,risky")).await.unwrap();
    assert!(String::from_utf8_lossy(&csv).contains("a@b.co,deliverable"));
    let mut stream = lists
        .download_stream("k3v9q2mx", Some("deliverable,risky"))
        .await
        .unwrap();
    let mut streamed = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.unwrap() {
        streamed.extend_from_slice(&chunk);
    }
    assert_eq!(streamed, csv);
    let m = lists.get_monitor("k3v9q2mx").await.unwrap();
    assert!(m.monitor.is_null() && m.runs[0].changed == 2);
    assert_eq!(
        lists.set_monitor("k3v9q2mx", 30).await.unwrap().monitor["interval_days"],
        30
    );
    lists.delete_monitor("k3v9q2mx").await.unwrap();
}

#[tokio::test]
async fn hooks_monitors_placement_enrich() {
    let server = MockServer::start().await;
    let mount =
        |m: &'static str, p: &'static str, r: ResponseTemplate| Mock::given(method(m)).and(path(p)).respond_with(r);
    Mock::given(method("POST"))
        .and(path("/v1/hooks"))
        .and(body_json(
            json!({"target_url": "https://example.com/hook", "event": "list.completed"}),
        ))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(json!({"id": 9, "event": "list.completed", "target_url": "https://example.com/hook"})),
        )
        .mount(&server)
        .await;
    for p in ["/v1/hooks/9", "/v1/monitors/3"] {
        Mock::given(method("DELETE"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;
    }
    mount(
        "GET",
        "/v1/monitors",
        ok(json!({"data": [{"id": 3, "kind": "ip", "target": "192.0.2.1"}], "limit": 5, "interval_hours": 6})),
    )
    .mount(&server)
    .await;
    Mock::given(method("POST"))
        .and(path("/v1/monitors"))
        .and(body_json(json!({"target": "example.com"})))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(json!({"id": 3, "kind": "domain", "verify_record": "mailsfit-verify=abc"})),
        )
        .mount(&server)
        .await;
    mount(
        "GET",
        "/v1/monitors/3",
        ok(
            json!({"monitor": {"id": 3, "listed": [{"zone": "zen", "subject": "x", "delist": null}]},
        "checks": [{"checked_at": "2026-12-01T00:00:00Z", "added": ["zen"]}]}),
        ),
    )
    .mount(&server)
    .await;
    mount("POST", "/v1/monitors/3/verify", ok(json!({"id": 3, "verified": true})))
        .mount(&server)
        .await;
    mount(
        "GET",
        "/v1/placement-tests",
        ok(json!({"data": [{"id": 4, "status": "waiting"}]})),
    )
    .mount(&server)
    .await;
    mount(
        "POST",
        "/v1/placement-tests",
        ResponseTemplate::new(201).set_body_json(json!({"id": 4, "token": "mf-tok", "score": null,
        "seeds": [{"address": "seed@gmail.com", "folder": null}]})),
    )
    .mount(&server)
    .await;
    mount(
        "GET",
        "/v1/placement-tests/4",
        ok(json!({"id": 4, "status": "done", "score": 75})),
    )
    .mount(&server)
    .await;
    mount(
        "POST",
        "/v1/placement-tests/4/sent",
        ok(json!({"id": 4, "sent_at": "2026-12-10T00:00:00Z"})),
    )
    .mount(&server)
    .await;
    Mock::given(method("POST"))
        .and(path("/v1/enrich"))
        .and(body_json(json!({"domain": "example.com"})))
        .respond_with(ok(
            json!({"domain": "example.com", "company": {"name": "Example", "socials": [["x", "https://x.com/e"]]},
            "mail": {"spf": "ok", "mx_hosts": ["mx.example.com"]}, "gravatar": null, "charged": true}),
        ))
        .mount(&server)
        .await;

    let c = common::client(&server);
    let hook = c
        .hooks()
        .subscribe("https://example.com/hook", HookEvent::ListCompleted)
        .await
        .unwrap();
    assert_eq!((hook.id, hook.event.as_str()), (9, "list.completed"));
    c.hooks().unsubscribe(9).await.unwrap();
    let ml = c.monitors().list().await.unwrap();
    assert_eq!((ml.limit, ml.data[0].target.as_str()), (5, "192.0.2.1"));
    assert_eq!(
        c.monitors()
            .create("example.com")
            .await
            .unwrap()
            .verify_record
            .as_deref(),
        Some("mailsfit-verify=abc")
    );
    let d = c.monitors().get(3).await.unwrap();
    assert_eq!(
        (d.monitor.listed[0].zone.as_str(), d.checks[0].added[0].as_str()),
        ("zen", "zen")
    );
    assert!(c.monitors().verify(3).await.unwrap().verified);
    c.monitors().delete(3).await.unwrap();
    assert_eq!(c.placement_tests().list().await.unwrap().len(), 1);
    let p = c.placement_tests().create().await.unwrap();
    assert!(p.token == "mf-tok" && p.score.is_none() && p.seeds[0].folder.is_none());
    assert_eq!(c.placement_tests().get(4).await.unwrap().score, Some(75));
    assert!(c.placement_tests().mark_sent(4).await.unwrap().sent_at.is_some());
    let e = c
        .enrich(&EnrichParams {
            domain: Some("example.com".into()),
            email: None,
        })
        .await
        .unwrap();
    assert!(e.company.name.as_deref() == Some("Example") && e.company.socials[0][1] == "https://x.com/e");
    assert!(e.mail.spf == "ok" && e.gravatar.is_none() && e.charged);
}

#[tokio::test]
async fn tools_and_finder_tasks() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/tools/dkim-checker"))
        .and(query_param("q", "example.com"))
        .and(query_param("selector", "s1"))
        .respond_with(ok(json!({"tool": "dkim-checker", "result": {"valid": true}})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/tools/spam-trap-checker"))
        .and(query_param("q", "jane@gmial.com"))
        .respond_with(ok(json!({"tool": "spam-trap-checker", "result": {"risk": "high",
            "signals": [{"code": "typo", "risk": "high", "detail": "gmial"}], "registered_days": null}})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/tools/email-finder"))
        .and(body_json(
            json!({"first_name": "Jane", "last_name": "Doe", "company": "Acme"}),
        ))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({"id": 12, "status_url": "/v1/tools/runs/12"})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/tools/domain-search"))
        .and(body_json(json!({"domain": "acme.com"})))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({"id": 13, "status_url": "/v1/tools/runs/13"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/tools/runs/12"))
        .respond_with(ok(json!({"id": 12, "results": []})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/finder/tasks"))
        .and(body_partial_json(json!({"domain": "acme.com", "first_name": "Jane"})))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({"id": 42, "status_url": "/v1/finder/tasks/42"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/finder/tasks/42"))
        .respond_with(sequence(
            1,
            json!({"id": 42, "status": "running", "results": []}),
            json!({"id": 42, "status": "done", "domain": "acme.com", "results": [
                {"email": "jane@acme.com", "status": "deliverable", "score": 90, "source": "pattern", "source_url": null}]}),
        ))
        .mount(&server)
        .await;

    let c = common::client(&server);
    let t = c.tools();
    let r = t.run("dkim-checker", "example.com", Some("s1")).await.unwrap();
    assert_eq!((r.tool.as_str(), &r.result["valid"]), ("dkim-checker", &json!(true)));
    let st = t.spam_trap_checker("jane@gmial.com").await.unwrap();
    assert!(st.result.risk == "high" && st.result.signals[0].code == "typo" && st.result.registered_days.is_none());
    let finder = EmailFinderParams {
        first_name: "Jane".into(),
        last_name: "Doe".into(),
        company: Some("Acme".into()),
        ..Default::default()
    };
    let run = t.email_finder(&finder).await.unwrap();
    assert_eq!((run.id, run.status_url.as_str()), (12, "/v1/tools/runs/12"));
    assert_eq!(t.domain_search("acme.com").await.unwrap().id, 13);
    assert_eq!(t.get_run(12).await.unwrap()["id"], 12);
    let params = FinderTaskParams {
        first_name: "Jane".into(),
        last_name: "Doe".into(),
        domain: Some("acme.com".into()),
        ..Default::default()
    };
    let task = c.finder_tasks().create(&params).await.unwrap();
    let done = c
        .finder_tasks()
        .wait_until_done(task.id, &common::fast())
        .await
        .unwrap();
    assert!(done.status == FinderTaskStatus::Done && done.results[0].email == "jane@acme.com");
    assert_eq!(done.domain.as_deref(), Some("acme.com"));
}

#[tokio::test]
async fn tolerates_unknown_enum_values() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok(json!({"id": "x", "status": "archived"})))
        .mount(&server)
        .await;
    assert_eq!(
        common::client(&server).lists().get("x").await.unwrap().status,
        ListStatus::Other
    );
}
