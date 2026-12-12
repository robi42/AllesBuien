//! A feed answer cannot make the window fetch anything.
//!
//! Qt loads images on its own: an `Image` from any address it is given, and a
//! `Text` left to guess its format from any `<img>` in its text. Either would
//! send a request past every check the app's transports make, so the app binds
//! no address a feed wrote and draws all its text as plain text.

use std::{
    io::ErrorKind,
    net::TcpListener,
    sync::Arc,
    time::{Duration, Instant},
};

use allesbuien_core::weather::{FeedApi, FeedFuture, WeatherData};
use allesbuien_harness::{
    HarnessBuilder,
    probe::{child, focused_window, grab_window, text_of},
};
use allesbuien_testkit::{SETTLE_BUDGET, fixtures::five_day_weather, pump_until};

/// How long a request is waited for once the window shows the answer. Qt asks
/// for an image as its item is given the address, within milliseconds.
const REQUEST_WINDOW: Duration = Duration::from_millis(500);

/// Answers with `address` everywhere a feed's own words reach the window.
struct HostileFeedApi {
    address: String,
}

impl HostileFeedApi {
    fn markup(&self, place: &str) -> String {
        format!("<img src='{}/{place}'>", self.address)
    }
}

impl FeedApi for HostileFeedApi {
    fn fetch(&self, _latitude: f64, _longitude: f64) -> FeedFuture<'_> {
        let mut answer: WeatherData = five_day_weather();
        let current = answer.current.as_mut().expect("the fixture's measurement");
        current.station_name = self.markup("station");
        current.condition = Some(self.markup("condition"));
        current.condition_code = String::new();
        current.observed_at.time_label = self.markup("observed");
        for day in &mut answer.forecast {
            day.condition_code = String::new();
            day.icon_url = format!("{}/icon.png", self.address);
            day.day_at.weekday_label = self.markup("weekday");
        }
        answer.rain_line = self.markup("rain");
        for point in &mut answer.rain_series {
            point.time_label = self.markup("axis");
        }
        Box::pin(async { Ok(answer) })
    }
}

#[test]
fn addresses_in_a_feed_answer_are_never_requested() {
    // Given: a service on this machine, and a feed that names it everywhere.
    let service = TcpListener::bind("127.0.0.1:0").expect("bind a loopback service");
    service
        .set_nonblocking(true)
        .expect("a service that can be asked without waiting");
    let feed = Arc::new(HostileFeedApi {
        address: format!("http://{}", service.local_addr().expect("a bound address")),
    });

    // When: the window draws the answer.
    let booted = HarnessBuilder::with_feed(feed.clone()).boot();
    pump_until(
        "the window shows the feed's own words",
        SETTLE_BUDGET,
        || {
            booted.process_events();
            // SAFETY: on the GUI thread of the live booted app, which outlives the
            // probes' results.
            unsafe {
                focused_window()
                    .and_then(|window| child(window, "conditionLabel"))
                    .is_some_and(|label| text_of(label) == feed.markup("condition"))
            }
        },
    );
    // SAFETY: as above.
    let drawn = unsafe { grab_window(focused_window().expect("the window is still focused")) };
    assert!(!drawn.is_null(), "the window should have been drawn");
    let shown = Instant::now();
    pump_until("a request had time to arrive", SETTLE_BUDGET, || {
        booted.process_events();
        shown.elapsed() > REQUEST_WINDOW
    });

    // Then
    let queued = service.accept().map(|(_stream, peer)| peer);
    assert!(
        matches!(&queued, Err(error) if error.kind() == ErrorKind::WouldBlock),
        "the window dialled the service: {queued:?}"
    );
}
