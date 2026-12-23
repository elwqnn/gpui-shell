use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDateTime, Timelike};
use futures::AsyncReadExt as _;
use gpui::http_client::{AsyncBody, HttpClient, Request, http::header::USER_AGENT};
use gpui::{AnyElement, App, Context, prelude::*};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use ui::patterns::cards::{self, CardButton, CardFace, Sky, WeatherHour, weather_hours};
use ui::{IconName, format};

use super::kept::Kept;
use super::{Card, CardDescriptor};
use crate::config::Config;
use crate::launcher::action::Action;
use crate::launcher::modules::config::edit_cards;
use crate::launcher::modules::web::url_encode;

const KEEP: Duration = Duration::from_mins(15);
const PLACES: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
/// Not the name of the shell: the server learns the place and nothing else.
const CLIENT: &str = "weather-card";
/// The hours after the current one.
const HOURS: usize = 5;

/// `None` for a city that Open-Meteo does not know.
type Answer = Option<Forecast>;

#[derive(Debug, PartialEq)]
struct Forecast {
    sky: Sky,
    condition: &'static str,
    temperature: i32,
    feels_like: i32,
    /// The hour of the day at the city, and its sky.
    hours: Vec<(u32, Sky)>,
}

pub struct WeatherCard {
    city: String,
}

impl Card for WeatherCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "weather",
        name: "Weather",
        icon: IconName::GlyphEllipse,
        description: "The sky, the temperature and the next hours",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        let city = Config::global(cx).launcher.cards.weather_city.trim();
        let city = city.to_string();
        if !city.is_empty() {
            Kept::refresh(&city, KEEP, load(cx.http_client(), city.clone()), cx);
        }
        cx.observe_global::<Kept<Answer>>(|_, cx| cx.notify())
            .detach();
        Self { city }
    }

    fn actions(&self, cx: &App) -> Vec<Action> {
        let no_place = |kept: &Kept<Answer>| matches!(kept.last, Some((_, None)));
        if self.city.is_empty() || Kept::get(&self.city, cx).is_some_and(no_place) {
            vec![edit_cards()]
        } else {
            Vec::new()
        }
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement {
        let kept = Kept::get(&self.city, cx);
        let mut card = look(face, &self.city, kept, Local::now());
        card.set_up = buttons.into_iter().next();
        card.into_any_element()
    }
}

fn look(
    face: CardFace,
    city: &str,
    kept: Option<&Kept<Answer>>,
    now: DateTime<Local>,
) -> cards::WeatherCard {
    let failed = kept.is_some_and(|kept| kept.failed);
    let last = kept.and_then(|kept| kept.last.as_ref());
    let hour = |(hour, sky)| WeatherHour {
        sky,
        time: format::clock(hour, 0).into(),
    };
    let next = (1..).map(|after| ((now.hour() + after) % 24, Sky::Unknown));
    let unknown = |temperature: Option<&str>, title: &str, detail: String| cards::WeatherCard {
        face,
        sky: Sky::Unknown,
        temperature: temperature.map(|text| text.to_string().into()),
        title: title.to_string().into(),
        detail: detail.into(),
        hours: next.clone().take(weather_hours(face)).map(hour).collect(),
        set_up: None,
    };
    let set_up = |title| unknown(None, title, "Set it in the settings".into());
    match last {
        _ if city.is_empty() => set_up("No city"),
        Some((_, None)) => set_up("City not found"),
        _ if failed => {
            let updated = last.map(|(at, _)| {
                let at = DateTime::<Local>::from(*at);
                format!("Updated {}", format::clock(at.hour(), at.minute()))
            });
            unknown(Some("--°"), "No connection", updated.unwrap_or_default())
        }
        None => unknown(Some("--°"), "", String::new()),
        Some((_, Some(forecast))) => {
            let hours = forecast.hours.iter().copied();
            cards::WeatherCard {
                face,
                sky: forecast.sky,
                temperature: Some(format!("{}°", forecast.temperature).into()),
                title: forecast.condition.into(),
                detail: format!("Feels like {}°", forecast.feels_like).into(),
                hours: hours.take(weather_hours(face)).map(hour).collect(),
                set_up: None,
            }
        }
    }
}

/// No error has the city or an address: it goes to the log.
async fn load(http: Arc<dyn HttpClient>, city: String) -> Result<Answer, &'static str> {
    let url = format!("{PLACES}?name={}&count=1", url_encode(&city));
    let places: Places = get(&*http, &url).await?;
    let Some(place) = places.results.first() else {
        return Ok(None);
    };
    let url = format!(
        "{FORECAST}?latitude={}&longitude={}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day\
         &hourly=temperature_2m,weather_code,is_day&forecast_hours={}&timezone=auto",
        place.latitude,
        place.longitude,
        HOURS + 1,
    );
    let weather: Weather = get(&*http, &url).await?;
    let forecast = weather.forecast();
    forecast.map(Some).ok_or("the weather has a wrong value")
}

async fn get<T: DeserializeOwned>(http: &dyn HttpClient, url: &str) -> Result<T, &'static str> {
    let request = Request::builder().uri(url).header(USER_AGENT, CLIENT);
    let request = request
        .body(AsyncBody::empty())
        .map_err(|_| "the weather address is not valid")?;
    let response = http.send(request).await;
    let mut response = response.map_err(|_| "no connection to the weather server")?;
    if !response.status().is_success() {
        return Err("the weather server refused the request");
    }
    let mut body = Vec::new();
    let read = response.body_mut().read_to_end(&mut body).await;
    read.map_err(|_| "the weather stopped halfway")?;
    serde_json::from_slice(&body).map_err(|_| "the weather has a wrong form")
}

/// The answer has no `results` for a name that it does not know.
#[derive(Deserialize)]
struct Places {
    #[serde(default)]
    results: Vec<Place>,
}

#[derive(Deserialize)]
struct Place {
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct Weather {
    current: Current,
    hourly: Hourly,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    apparent_temperature: f64,
    weather_code: u8,
    is_day: u8,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    weather_code: Vec<u8>,
    is_day: Vec<u8>,
}

impl Weather {
    /// `None` with a value that no weather has.
    fn forecast(self) -> Option<Forecast> {
        let degrees = |value: f64| (value.abs() < 100.).then_some(value.round() as i32);
        let Self { current, hourly } = self;
        let codes = hourly.weather_code.iter().zip(&hourly.is_day);
        let hours = hourly.time.iter().zip(codes).skip(1).take(HOURS);
        let hours = hours.map(|(time, (code, day))| {
            let time = NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M").ok()?;
            Some((time.hour(), sky(*code, *day == 1)?.0))
        });
        let hours = hours.collect::<Option<Vec<_>>>()?;
        let (sky, condition) = sky(current.weather_code, current.is_day == 1)?;
        (hours.len() == HOURS).then_some(Forecast {
            sky,
            condition,
            temperature: degrees(current.temperature_2m)?,
            feels_like: degrees(current.apparent_temperature)?,
            hours,
        })
    }
}

/// The sky and the name of a WMO weather code. `None` for a code that
/// Open-Meteo does not have.
fn sky(code: u8, day: bool) -> Option<(Sky, &'static str)> {
    let name = match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51..=55 => "Drizzle",
        56 | 57 | 66 | 67 => "Freezing rain",
        61 | 80 => "Light rain",
        63 | 81 => "Rain",
        65 | 82 => "Heavy rain",
        71 | 85 => "Light snow",
        73 | 77 => "Snow",
        75 | 86 => "Heavy snow",
        95..=99 => "Storm",
        _ => return None,
    };
    let sky = match code {
        0..=2 if !day => Sky::Night,
        0 | 1 => Sky::Clear,
        2 => Sky::PartlyCloudy,
        3 => Sky::Cloudy,
        45 | 48 => Sky::Fog,
        51..=53 | 61 | 80 if day => Sky::Showers,
        51..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        _ => Sky::Storm,
    };
    Some((sky, name))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::SystemTime;

    use chrono::TimeZone;
    use gpui::TestAppContext;
    use gpui::http_client::{FakeHttpClient, Response};
    use serde_json::{Value, json};

    use super::*;

    const WIDE: CardFace = CardFace { compact: false };

    fn answer() -> Value {
        json!({
            "current": {
                "temperature_2m": 12.4,
                "apparent_temperature": -0.4,
                "weather_code": 80,
                "is_day": 1,
            },
            "hourly": {
                "time": [
                    "2026-12-23T19:00", "2026-12-23T20:00", "2026-12-23T21:00",
                    "2026-12-23T22:00", "2026-12-23T23:00", "2026-12-24T00:00",
                ],
                "weather_code": [80, 3, 1, 0, 80, 71],
                "is_day": [1, 1, 1, 0, 0, 0],
            },
        })
    }

    fn parse(answer: Value) -> Option<Forecast> {
        serde_json::from_value::<Weather>(answer).ok()?.forecast()
    }

    #[test]
    fn an_answer_gives_the_weather_of_now_and_of_five_hours() {
        let forecast = parse(answer()).unwrap();
        let hours = [
            (20, Sky::Cloudy),
            (21, Sky::Clear),
            (22, Sky::Night),
            (23, Sky::Rain),
            (0, Sky::Snow),
        ];
        let expected = Forecast {
            sky: Sky::Showers,
            condition: "Light rain",
            temperature: 12,
            feels_like: 0,
            hours: hours.to_vec(),
        };
        assert_eq!(forecast, expected);
    }

    #[test]
    fn an_answer_with_a_missing_or_wrong_value_is_no_weather() {
        for (path, value) in [
            ("/current", Value::Null),
            ("/current/temperature_2m", json!("12")),
            ("/current/temperature_2m", json!(1e9)),
            ("/current/weather_code", json!(42)),
            ("/current/weather_code", json!(-1)),
            ("/hourly/time", json!([])),
            ("/hourly/time/3", json!("later")),
            ("/hourly/weather_code", json!([80, 3, 1])),
            ("/hourly/is_day", Value::Null),
        ] {
            let mut answer = answer();
            *answer.pointer_mut(path).unwrap() = value;
            assert_eq!(parse(answer), None, "{path}");
        }
        assert_eq!(parse(json!({"error": true})), None);
    }

    #[test]
    fn each_code_has_a_sky_by_day_and_by_night() {
        for (code, day, night) in [
            (0, Sky::Clear, Sky::Night),
            (2, Sky::PartlyCloudy, Sky::Night),
            (3, Sky::Cloudy, Sky::Cloudy),
            (48, Sky::Fog, Sky::Fog),
            (53, Sky::Showers, Sky::Rain),
            (55, Sky::Rain, Sky::Rain),
            (61, Sky::Showers, Sky::Rain),
            (67, Sky::Rain, Sky::Rain),
            (77, Sky::Snow, Sky::Snow),
            (80, Sky::Showers, Sky::Rain),
            (82, Sky::Rain, Sky::Rain),
            (86, Sky::Snow, Sky::Snow),
            (99, Sky::Storm, Sky::Storm),
        ] {
            let skies = [true, false].map(|day| sky(code, day).map(|(sky, _)| sky));
            assert_eq!(skies, [Some(day), Some(night)], "{code}");
        }
        assert_eq!(sky(42, true), None);
    }

    fn kept(last: Option<(SystemTime, Answer)>, failed: bool) -> Kept<Answer> {
        let mut kept = Kept::default();
        (kept.last, kept.failed) = (last, failed);
        kept
    }

    #[test]
    fn each_state_has_its_text() {
        let now = Local.with_ymd_and_hms(2026, 12, 23, 22, 40, 0).unwrap();
        let at = SystemTime::from(now) - Duration::from_hours(11);
        let text = |city: &str, kept: Option<Kept<Answer>>| {
            let card = look(WIDE, city, kept.as_ref(), now);
            let temperature = card.temperature.unwrap_or_default();
            let hours: Vec<_> = card.hours.iter().map(|hour| &*hour.time).collect();
            assert_eq!(hours.len(), 5);
            let first = hours[..2].join(" ");
            format!("{temperature}|{}|{}|{first}", card.title, card.detail)
        };
        let weather = || Some((at, parse(answer())));
        let set_up = "Set it in the settings";
        assert_eq!(text("", None), format!("|No city|{set_up}|23:00 00:00"));
        assert_eq!(
            text("Paris", Some(kept(Some((at, None)), false))),
            format!("|City not found|{set_up}|23:00 00:00")
        );
        assert_eq!(text("Paris", None), "--°|||23:00 00:00");
        assert_eq!(
            text("Paris", Some(kept(None, true))),
            "--°|No connection||23:00 00:00"
        );
        assert_eq!(
            text("Paris", Some(kept(weather(), true))),
            "--°|No connection|Updated 11:40|23:00 00:00"
        );
        assert_eq!(
            text("Paris", Some(kept(weather(), false))),
            "12°|Light rain|Feels like 0°|20:00 21:00"
        );
    }

    #[gpui::test]
    async fn a_request_has_the_city_and_then_the_place(cx: &mut TestAppContext) {
        let http = FakeHttpClient::create(|request| async move {
            assert_eq!(request.headers()[USER_AGENT], CLIENT);
            assert_eq!(request.headers().len(), 1);
            let uri = request.uri().to_string();
            let body = if uri == format!("{PLACES}?name=S%C3%A3o%20Paulo&count=1") {
                json!({"results": [{"latitude": 48.85, "longitude": 2.35, "name": "x"}]})
            } else if uri.starts_with(PLACES) {
                json!({"generationtime_ms": 1})
            } else {
                assert!(uri.starts_with(&format!("{FORECAST}?latitude=48.85&longitude=2.35&")));
                answer()
            };
            Ok(Response::new(body.to_string().into()))
        });
        assert_eq!(load(http.clone(), "Nowhere".into()).await, Ok(None));
        let found = load(http, "São Paulo".into()).await;
        assert_eq!(found, Ok(parse(answer())));

        let refused = FakeHttpClient::with_404_response();
        assert!(load(refused, "Paris".into()).await.is_err());
        let _ = cx;
    }

    #[gpui::test]
    fn no_city_makes_no_request(cx: &mut TestAppContext) {
        let count = std::sync::Arc::new(AtomicU32::new(0));
        let requests = count.clone();
        let open = |city: &str| {
            cx.update(|cx| {
                let requests = requests.clone();
                cx.set_http_client(FakeHttpClient::create(move |_| {
                    requests.fetch_add(1, Ordering::Relaxed);
                    async { Ok(Response::new("{}".into())) }
                }));
                let mut config = Config::default();
                config.launcher.cards.weather_city = city.into();
                cx.set_global(config);
                cx.new(WeatherCard::new);
            });
            cx.run_until_parked();
            count.load(Ordering::Relaxed)
        };
        assert_eq!(open("  "), 0);
        assert_eq!(open("Paris"), 1);
        assert_eq!(open("Paris"), 1);
    }
}
