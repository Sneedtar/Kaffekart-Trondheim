//! Integrasjonstester mot en ekte PostgreSQL-database.
//!
//! Krever `DATABASE_URL` (f.eks. postgres://postgres:postgres@localhost:5432/kaffekart).
//! `sqlx::test` oppretter en egen, tom testdatabase per test og kjører migreringene.
//! Kaféene som opprettes her er fiktive testdata.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use kaffekart::collectors::website::html_to_text;
use kaffekart::config::Config;
use kaffekart::services::{normalize, prices};
use kaffekart::{api, AppState};
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;

fn app_with(pool: PgPool, cfg: Config) -> Router {
    api::router(AppState::new(pool, cfg).expect("state"))
}

fn app(pool: PgPool) -> Router {
    app_with(pool, Config::for_tests(String::new()))
}

async fn cafe(pool: &PgPool, name: &str, lat: f64, lng: f64) -> i64 {
    let nb = kaffekart::services::geo::neighborhood_for(lat, lng);
    sqlx::query_scalar(
        "INSERT INTO cafes (name, latitude, longitude, neighborhood) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(name)
    .bind(lat)
    .bind(lng)
    .bind(nb)
    .fetch_one(pool)
    .await
    .expect("insert cafe")
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>, ip: &str) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri).header("x-forwarded-for", ip);
    let body = match body {
        Some(b) => {
            req = req.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.clone().oneshot(req.body(body).expect("request")).await.expect("response");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

async fn get(app: &Router, uri: &str) -> (StatusCode, Value) {
    call(app, "GET", uri, None, "10.0.0.1").await
}

async fn submit(app: &Router, ip: &str, body: Value) -> (StatusCode, Value) {
    call(app, "POST", "/api/prices/submit", Some(body), ip).await
}

#[sqlx::test(migrations = "../database/migrations")]
async fn coffee_types_and_health(pool: PgPool) {
    let app = app(pool);
    let (s, body) = get(&app, "/api/coffee-types").await;
    assert_eq!(s, StatusCode::OK);
    let codes: Vec<&str> = body["data"].as_array().unwrap().iter().map(|t| t["code"].as_str().unwrap()).collect();
    assert_eq!(codes, ["svart_kaffe", "filterkaffe", "espresso", "americano", "cappuccino", "caffe_latte"]);

    let (s, body) = get(&app, "/api/health").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    let (s, body) = get(&app, "/api/finnes-ikke").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[sqlx::test(migrations = "../database/migrations")]
async fn submit_then_rank_and_confirm(pool: PgPool) {
    let a = cafe(&pool, "Testkafé A", 63.4305, 10.3951).await;
    let b = cafe(&pool, "Testkafé B", 63.4290, 10.4035).await;
    let app = app(pool);

    let (s, body) = submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "cappuccino", "price_nok": 52, "size_ml": 250})).await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["outcome"], "published_unverified");

    let (s, _) = submit(&app, "2.2.2.2", json!({"cafe_id": b, "coffee_type": "cappuccino", "price_nok": 45, "size_ml": 250})).await;
    assert_eq!(s, StatusCode::CREATED);

    // Rangering: billigst først
    let (s, body) = get(&app, "/api/prices/cheapest?coffee_type=cappuccino").await;
    assert_eq!(s, StatusCode::OK);
    let results = body["data"][0]["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["cafe_name"], "Testkafé B");
    assert_eq!(results[0]["price_nok"], 45.0);
    assert_eq!(results[0]["price_per_100ml"], 18.0);
    assert_eq!(results[0]["verification_status"], "unverified");
    assert_eq!(results[0]["neighborhood"], "Bakklandet");

    // En annen person bekrefter samme pris -> community
    let (_, body) = submit(&app, "3.3.3.3", json!({"cafe_id": b, "coffee_type": "cappuccino", "price_nok": 45.4, "size_ml": 250})).await;
    assert_eq!(body["data"]["outcome"], "published_community", "{body}");

    // Samme person igjen samme døgn -> 409
    let (s, body) = submit(&app, "3.3.3.3", json!({"cafe_id": b, "coffee_type": "cappuccino", "price_nok": 45, "size_ml": 250})).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "conflict");

    // Uten coffee_type: grupper for alle seks typer
    let (_, body) = get(&app, "/api/prices/cheapest").await;
    assert_eq!(body["data"].as_array().unwrap().len(), 6);

    // Kafé-listen viser billigste pris
    let (_, body) = get(&app, "/api/cafes?with_prices=true").await;
    assert_eq!(body["data"][0]["name"], "Testkafé B");
    assert_eq!(body["data"][0]["price_count"], 1);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn validation_errors_are_structured(pool: PgPool) {
    let a = cafe(&pool, "Testkafé", 63.43, 10.39).await;
    let app = app(pool);
    let (s, body) = submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "mokka", "price_nok": 900, "size_ml": 3})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "validation_error");
    let fields: Vec<&str> = body["error"]["details"].as_array().unwrap().iter().map(|d| d["field"].as_str().unwrap()).collect();
    assert_eq!(fields, ["coffee_type", "price_nok", "size_ml"]);

    let (s, body) = submit(&app, "1.1.1.1", json!({"cafe_id": 99999, "coffee_type": "espresso", "price_nok": 30})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{body}");

    let (s, body) = call(&app, "POST", "/api/prices/submit", Some(json!("ikke et objekt")), "1.1.1.1").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");

    let (s, _) = get(&app, "/api/cafes/nearby?lat=999&lng=10").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = get(&app, "/api/prices?sort=distance").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = get(&app, "/api/prices?limit=abc").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn honeypot_stores_nothing(pool: PgPool) {
    let a = cafe(&pool, "Testkafé", 63.43, 10.39).await;
    let app = app(pool.clone());
    let (s, _) = submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "espresso", "price_nok": 30, "website": "spam.example"})).await;
    assert_eq!(s, StatusCode::CREATED);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM price_submissions").fetch_one(&pool).await.unwrap();
    assert_eq!(n, 0);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn reports_mark_price_disputed(pool: PgPool) {
    let a = cafe(&pool, "Testkafé", 63.43, 10.39).await;
    let app = app(pool);
    let (_, body) = submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "espresso", "price_nok": 20})).await;
    let price_id = body["data"]["price_id"].as_i64().unwrap();

    let (s, body) = call(&app, "POST", "/api/prices/report", Some(json!({"price_id": price_id, "reason": "wrong_price", "suggested_price_nok": 34})), "9.9.9.9").await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["price_status"], "disputed");

    // Samme person kan ikke rapportere to ganger
    let (s, _) = call(&app, "POST", "/api/prices/report", Some(json!({"price_id": price_id, "reason": "other"})), "9.9.9.9").await;
    assert_eq!(s, StatusCode::CONFLICT);

    // Omstridte priser vises ikke i rangeringen, men vises på kafésiden
    let (_, body) = get(&app, "/api/prices?coffee_type=espresso").await;
    assert_eq!(body["data"].as_array().unwrap().len(), 0);
    let (_, body) = get(&app, &format!("/api/cafes/{a}")).await;
    assert_eq!(body["data"]["prices"][0]["verification_status"], "disputed");

    // Ugyldig årsak
    let (s, _) = call(&app, "POST", "/api/prices/report", Some(json!({"price_id": price_id, "reason": "jeg liker ikke kaffe"})), "8.8.8.8").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn nearby_and_distance_filter(pool: PgPool) {
    let near = cafe(&pool, "Nær", 63.4306, 10.3952).await;
    let mid = cafe(&pool, "Midt", 63.4342, 10.4128).await; // ~1 km
    let _far = cafe(&pool, "Langt unna", 63.4095, 10.3560).await; // ~3 km
    let app = app(pool);
    submit(&app, "1.1.1.1", json!({"cafe_id": mid, "coffee_type": "americano", "price_nok": 39})).await;
    submit(&app, "1.1.1.2", json!({"cafe_id": near, "coffee_type": "americano", "price_nok": 49})).await;

    let (s, body) = get(&app, "/api/cafes/nearby?lat=63.4305&lng=10.3951&radius_m=1500").await;
    assert_eq!(s, StatusCode::OK);
    let names: Vec<&str> = body["data"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Nær", "Midt"]);
    assert!(body["data"][0]["distance_m"].as_f64().unwrap() < 20.0);

    let (_, body) = get(&app, "/api/prices?coffee_type=americano&lat=63.4305&lng=10.3951&max_distance_m=500").await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
    assert_eq!(body["data"][0]["cafe_name"], "Nær");

    let (_, body) = get(&app, "/api/prices?coffee_type=americano&lat=63.4305&lng=10.3951&sort=distance").await;
    assert_eq!(body["data"][0]["cafe_name"], "Nær");
    let (_, body) = get(&app, "/api/prices?coffee_type=americano").await;
    assert_eq!(body["data"][0]["cafe_name"], "Midt");

    let (_, body) = get(&app, "/api/prices?neighborhood=solsiden").await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn history_is_recorded_on_change(pool: PgPool) {
    let a = cafe(&pool, "Testkafé", 63.43, 10.39).await;
    let app = app(pool);
    submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "filterkaffe", "price_nok": 35})).await;
    submit(&app, "1.1.1.2", json!({"cafe_id": a, "coffee_type": "filterkaffe", "price_nok": 38})).await;

    let (s, body) = get(&app, &format!("/api/prices/history?cafe_id={a}&coffee_type=filterkaffe")).await;
    assert_eq!(s, StatusCode::OK);
    let prices: Vec<f64> = body["data"].as_array().unwrap().iter().map(|p| p["price_nok"].as_f64().unwrap()).collect();
    assert_eq!(prices, [35.0, 38.0]);

    let (_, body) = get(&app, "/api/prices/history?coffee_type=filterkaffe&days=30").await;
    assert_eq!(body["meta"]["kind"], "city");
    assert_eq!(body["data"][0]["samples"], 2);

    let (s, _) = get(&app, "/api/prices/history").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn source_prices_are_protected_and_admin_can_approve(pool: PgPool) {
    let a = cafe(&pool, "Testkafé", 63.43, 10.39).await;

    // Pris fra kaféens nettside (simulert via parseren)
    let html = "<html><body><ul><li>Cappuccino 54,-</li></ul></body></html>";
    let cands = normalize::parse_menu_text(&html_to_text(html), "https://testkafe.example/meny");
    assert_eq!(cands.len(), 1);
    assert!(prices::save_collected(&pool, a, &cands[0], "website").await.unwrap());

    let app = app(pool);
    let (_, body) = submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "cappuccino", "price_nok": 30})).await;
    assert_eq!(body["data"]["outcome"], "pending_review", "{body}");
    let submission_id = body["data"]["submission_id"].as_i64().unwrap();

    let (_, body) = get(&app, "/api/prices?coffee_type=cappuccino").await;
    assert_eq!(body["data"][0]["price_nok"], 54.0);
    assert_eq!(body["data"][0]["verification_status"], "source");
    assert_eq!(body["data"][0]["source_url"], "https://testkafe.example/meny");

    // Bekreftelse av samme pris
    let (_, body) = submit(&app, "1.1.1.2", json!({"cafe_id": a, "coffee_type": "cappuccino", "price_nok": 54})).await;
    assert_eq!(body["data"]["outcome"], "confirmed");

    // Admin: uten token -> 401, med token -> godkjent som verifisert
    let (s, _) = get(&app, "/api/admin/submissions").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let req = Request::builder()
        .method("POST")
        .uri(format!("/api/admin/submissions/{submission_id}/approve"))
        .header("authorization", "Bearer test-admin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let (_, body) = get(&app, "/api/prices?coffee_type=cappuccino").await;
    assert_eq!(body["data"][0]["price_nok"], 30.0);
    assert_eq!(body["data"][0]["verification_status"], "verified");
}

#[sqlx::test(migrations = "../database/migrations")]
async fn unit_price_sorting(pool: PgPool) {
    let a = cafe(&pool, "Stor kopp", 63.43, 10.39).await;
    let b = cafe(&pool, "Liten kopp", 63.431, 10.391).await;
    let app = app(pool);
    submit(&app, "1.1.1.1", json!({"cafe_id": a, "coffee_type": "caffe_latte", "price_nok": 60, "size_ml": 500})).await;
    submit(&app, "1.1.1.2", json!({"cafe_id": b, "coffee_type": "caffe_latte", "price_nok": 50, "size_ml": 250})).await;

    let (_, body) = get(&app, "/api/prices?coffee_type=caffe_latte&sort=price").await;
    assert_eq!(body["data"][0]["cafe_name"], "Liten kopp");
    let (_, body) = get(&app, "/api/prices?coffee_type=caffe_latte&sort=price_per_100ml").await;
    assert_eq!(body["data"][0]["cafe_name"], "Stor kopp");
    assert_eq!(body["data"][0]["price_per_100ml"], 12.0);
    let (_, body) = get(&app, "/api/prices?coffee_type=caffe_latte&size_ml=250").await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = "../database/migrations")]
async fn write_rate_limit(pool: PgPool) {
    let a = cafe(&pool, "Testkafé", 63.43, 10.39).await;
    let mut cfg = Config::for_tests(String::new());
    cfg.rate_limit.write_per_hour = 2;
    let app = app_with(pool, cfg);
    for t in ["espresso", "americano"] {
        let (s, _) = submit(&app, "5.5.5.5", json!({"cafe_id": a, "coffee_type": t, "price_nok": 30})).await;
        assert_eq!(s, StatusCode::CREATED);
    }
    let (s, body) = submit(&app, "5.5.5.5", json!({"cafe_id": a, "coffee_type": "cappuccino", "price_nok": 40})).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["code"], "rate_limited");
    // Andre IP-er påvirkes ikke
    let (s, _) = submit(&app, "6.6.6.6", json!({"cafe_id": a, "coffee_type": "cappuccino", "price_nok": 40})).await;
    assert_eq!(s, StatusCode::CREATED);
}
