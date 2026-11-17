//! The service's HTTP API, exercised in-process through the router.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use twistforge_service::{AppState, ServiceConfig, router};

/// A fresh service with the default configuration.
fn app() -> Router {
    router(AppState::new(ServiceConfig::default()))
}

/// Sends one request through the router and returns its status and body.
async fn call(app: &Router, request: Request<Body>) -> (StatusCode, String) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// Starts a job, asserts that it was accepted, and returns its id.
async fn start(app: &Router, request: Value) -> String {
    let (status, body) = call(
        app,
        Request::post("/solve")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(request.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let started: Value = serde_json::from_str(&body).unwrap();
    started["jobId"].as_str().unwrap().to_owned()
}

/// Reads a job's event stream to its end and returns the events as (name, data) pairs.
async fn events(app: &Router, id: &str) -> Vec<(String, Value)> {
    let (status, body) = call(
        app,
        Request::get(format!("/jobs/{id}/events"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    body.split("\n\n")
        .filter_map(|block| {
            let name = block.lines().find_map(|l| l.strip_prefix("event: "))?;
            let data = block.lines().find_map(|l| l.strip_prefix("data: "))?;
            Some((name.to_owned(), serde_json::from_str(data).unwrap()))
        })
        .collect()
}

#[tokio::test]
async fn health_reports_the_engine() {
    let (status, body) = call(&app(), Request::get("/health").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let health: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["engine"]["name"], "twistforge-engine");
    // No tables directory was given: the optimal 3×3×3 is unavailable, and says why.
    let optimal = health["optimal"].as_str().unwrap();
    assert!(optimal.starts_with("unavailable"), "{optimal}");
}

#[tokio::test]
async fn an_optimal_three_by_three_without_tables_fails_with_a_reason() {
    let app = app();
    let id = start(
        &app,
        json!({"kind": "solve", "puzzle": {"family": "cube", "size": 3},
               "moves": "R U F'", "method": "optimal"}),
    )
    .await;
    let events = events(&app, &id).await;
    let (name, last) = events.last().unwrap();
    assert_eq!(name, "failed", "{last}");
    assert!(
        last["message"].as_str().unwrap().contains("tables"),
        "{last}"
    );
}

#[tokio::test]
async fn a_job_streams_to_its_result_and_the_stream_ends() {
    let app = app();
    let id = start(
        &app,
        json!({"kind": "enumerate", "generators": [[1, 2, 3, 0], [1, 0, 2, 3]]}),
    )
    .await;
    let events = events(&app, &id).await;
    let (name, last) = events.last().unwrap();
    assert_eq!(name, "done");
    assert_eq!(last["result"]["order"], 24);
    assert!(
        events[..events.len() - 1]
            .iter()
            .all(|(n, _)| n == "progress")
    );

    // A late reader still gets the answer.
    let again = self::events(&app, &id).await;
    assert_eq!(again.last().unwrap().0, "done");
}

#[tokio::test]
async fn a_cube_is_counted_through_the_service() {
    let app = app();
    let id = start(
        &app,
        json!({"kind": "countStates", "puzzle": {"family": "cube", "size": 3}}),
    )
    .await;
    let events = events(&app, &id).await;
    let (name, last) = events.last().unwrap();
    assert_eq!(name, "done");
    assert_eq!(last["result"]["distinct"], "43252003274489856000");
}

#[tokio::test]
async fn a_pyraminx_is_counted_and_solved_through_the_service() {
    let app = app();
    let id = start(
        &app,
        json!({"kind": "countStates", "puzzle": {"family": "pyraminx", "size": 3}}),
    )
    .await;
    let counted = events(&app, &id).await;
    assert_eq!(counted.last().unwrap().1["result"]["distinct"], "75582720");
    let id = start(
        &app,
        json!({"kind": "solve", "puzzle": {"family": "pyraminx", "size": 3}, "moves": "U L' r"}),
    )
    .await;
    let solved = events(&app, &id).await;
    let (name, last) = solved.last().unwrap();
    assert_eq!(name, "done");
    assert_eq!(last["result"]["method"], "optimal");
    assert!(last["result"]["metrics"]["htm"].as_u64().unwrap() <= 3);
    // The Master Pyraminx, by commutators.
    let id = start(
        &app,
        json!({"kind": "solve", "puzzle": {"family": "pyraminx", "size": 4},
               "moves": "U 2R' b 3L"}),
    )
    .await;
    let solved = events(&app, &id).await;
    let (name, last) = solved.last().unwrap();
    assert_eq!(name, "done");
    assert_eq!(last["result"]["method"], "commutator");
}

#[tokio::test]
async fn a_cube_is_solved_through_the_service() {
    let app = app();
    let id = start(
        &app,
        json!({"kind": "solve", "puzzle": {"family": "cube", "size": 3}, "moves": "R U R' F2"}),
    )
    .await;
    let events = events(&app, &id).await;
    let (name, last) = events.last().unwrap();
    assert_eq!(name, "done");
    assert_eq!(last["result"]["method"], "twoPhase");
    assert!(last["result"]["metrics"]["htm"].as_u64().unwrap() <= 4);
}

#[tokio::test]
async fn an_invalid_job_fails_through_the_stream() {
    let app = app();
    let id = start(&app, json!({"kind": "enumerate", "generators": []})).await;
    assert_eq!(events(&app, &id).await.last().unwrap().0, "failed");
}

#[tokio::test]
async fn a_request_of_unknown_kind_is_refused() {
    let (status, _) = call(
        &app(),
        Request::post("/solve")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"kind":"teleport"}"#))
            .unwrap(),
    )
    .await;
    assert!(status.is_client_error(), "{status}");
}

#[tokio::test]
async fn delete_cancels_a_running_job() {
    let app = app();
    // The symmetric group on 10 points has 3.6 M elements: seconds of work, cancelled in ms.
    let id = start(
        &app,
        json!({
            "kind": "enumerate",
            "generators": [[1, 2, 3, 4, 5, 6, 7, 8, 9, 0], [1, 0, 2, 3, 4, 5, 6, 7, 8, 9]],
            "maxStates": 5_000_000
        }),
    )
    .await;
    let (status, _) = call(
        &app,
        Request::delete(format!("/jobs/{id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(events(&app, &id).await.last().unwrap().0, "cancelled");
}

#[tokio::test]
async fn unknown_jobs_are_not_found() {
    let app = app();
    let id = uuid::Uuid::new_v4();
    let (status, _) = call(
        &app,
        Request::get(format!("/jobs/{id}/events"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &app,
        Request::delete(format!("/jobs/{id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
