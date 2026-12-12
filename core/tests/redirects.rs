//! What the real transports do when an answer points them somewhere else.
//!
//! A redirect policy cannot be asked its opinion: reqwest keeps the type it
//! judges private, so only a client that is answered with a redirect shows what
//! it follows. These tests answer one, over loopback sockets and never the
//! network, which needs the reactor the crate's unit tests do without.
//!
//! `service` stands for anything the machine or its network runs for itself.
//! Each test ends by asking whether anybody connected to it, because an error
//! alone could also mean the request was sent and its answer disliked.

use std::{
    io::{ErrorKind, Read, Write},
    net::TcpListener,
    thread,
};

use allesbuien_core::{
    radar::{RadarApi, RadarError},
    radar_transport::ReqwestRadarApi,
    status::{radar_message, weather_message},
    weather::{FeedApi, ReqwestFeedApi, WeatherError},
};

/// The least a frame can be: a header naming one pixel, and an end.
const FRAME: &[u8] = b"\x89PNG\r\n\x1a\n\
    \0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\0\0\0\0\
    \0\0\0\0IEND\0\0\0\0";

/// Serves `answers`, one connection each and in order, and returns its address.
fn vendor(answers: Vec<Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback vendor");
    let address = address_of(&listener);
    thread::spawn(move || {
        for answer in answers {
            let (mut stream, _peer) = listener.accept().expect("accept a request");
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                request.extend_from_slice(&byte);
            }
            stream.write_all(&answer).expect("answer a request");
        }
    });
    address
}

fn address_of(listener: &TcpListener) -> String {
    format!("http://{}", listener.local_addr().expect("a bound address"))
}

fn redirect_to(location: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .into_bytes()
}

fn ok(body: &[u8]) -> Vec<u8> {
    let length = body.len();
    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
    [head.as_bytes(), body].concat()
}

/// A listener nobody answers, whose queue remembers whoever connected.
fn service() -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback service");
    listener
        .set_nonblocking(true)
        .expect("a service that can be asked without waiting");
    listener
}

fn assert_untouched(service: &TcpListener) {
    let queued = service.accept().map(|(_stream, peer)| peer);
    assert!(
        matches!(&queued, Err(error) if error.kind() == ErrorKind::WouldBlock),
        "the service was dialled: {queued:?}"
    );
}

fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime for the sockets")
        .block_on(future)
}

#[test]
fn a_frame_address_naming_another_service_is_never_dialled() {
    // Given: metadata whose frame address is a service beside the radar's host.
    let service = service();
    let api = ReqwestRadarApi::new("https://image.buienradar.nl").expect("client should build");

    // When
    let refused = run(api.frame(&address_of(&service)));

    // Then
    assert_untouched(&service);
    assert!(
        matches!(&refused, Err(RadarError::ForeignAddress { .. })),
        "{refused:?}"
    );
}

#[test]
fn a_frame_redirected_to_another_service_is_never_followed() {
    // Given: the radar's own host, forwarding a frame to a service beside it.
    let service = service();
    let radar = vendor(vec![redirect_to(&address_of(&service))]);
    let api = ReqwestRadarApi::new(&radar).expect("client should build");

    // When
    let refused = run(api.frame(&radar)).expect_err("the forward should be refused");

    // Then: the answer is what was wrong, so the connection is not blamed.
    assert_untouched(&service);
    assert!(
        matches!(&refused, RadarError::Request(error) if error.is_redirect()),
        "{refused:?}"
    );
    let message = radar_message(&refused, false);
    assert!(message.contains("unexpected data"), "{message}");
}

#[test]
fn a_frame_redirected_within_its_own_host_is_followed() {
    // Given: the forward every live frame address answers with.
    let radar = vendor(vec![redirect_to("/cdn/frame.png"), ok(FRAME)]);
    let api = ReqwestRadarApi::new(&radar).expect("client should build");

    // When / Then
    assert_eq!(run(api.frame(&radar)).expect("a followed frame"), FRAME);
}

#[test]
fn a_redirect_loop_still_ends() {
    // Given: a host that forwards to itself for longer than ten hops.
    let radar = vendor(vec![redirect_to("/again"); 11]);
    let api = ReqwestRadarApi::new(&radar).expect("client should build");

    // When
    let refused = run(api.frame(&radar)).expect_err("the loop should be refused");

    // Then
    assert!(
        matches!(&refused, RadarError::Request(error) if error.is_redirect()),
        "{refused:?}"
    );
}

#[test]
fn a_feed_redirected_to_another_service_is_never_followed() {
    // Given
    let service = service();
    let feed = vendor(vec![redirect_to(&address_of(&service))]);
    let api = ReqwestFeedApi::new(feed, "http://127.0.0.1:9").expect("client should build");

    // When
    let refused = run(api.fetch(52.37, 4.84)).expect_err("the forward should be refused");

    // Then
    assert_untouched(&service);
    assert!(
        matches!(&refused, WeatherError::FeedRequest(error) if error.is_redirect()),
        "{refused:?}"
    );
    let message = weather_message(&refused, false);
    assert!(message.contains("unexpected data"), "{message}");
}

#[test]
fn the_coordinates_are_never_forwarded_to_another_service() {
    // Given: a feed that answers, and a rain address that forwards its request,
    // which carries the viewer's location, to somewhere else.
    let service = service();
    let feed = vendor(vec![ok(b"{}")]);
    let rain = vendor(vec![redirect_to(&address_of(&service))]);
    let api = ReqwestFeedApi::new(feed, rain).expect("client should build");

    // When
    let refused = run(api.fetch(52.37, 4.84)).expect_err("the forward should be refused");

    // Then
    assert_untouched(&service);
    assert!(
        matches!(&refused, WeatherError::RaintextRequest(error) if error.is_redirect()),
        "{refused:?}"
    );
    let message = weather_message(&refused, false);
    assert!(message.contains("unexpected data"), "{message}");
}
