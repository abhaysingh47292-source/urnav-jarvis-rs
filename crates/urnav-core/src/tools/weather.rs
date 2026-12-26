//! Zero-API-key live weather client powered by Open-Meteo + IP geolocation fallback.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WeatherCondition {
    #[default]
    Clear,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunderstorm,
}

impl WeatherCondition {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear Sky",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Misty Fog",
            Self::Drizzle => "Light Drizzle",
            Self::Rain => "Rain",
            Self::Snow => "Snowfall",
            Self::Thunderstorm => "Thunderstorm",
        }
    }

    pub fn from_wmo(code: i64) -> Self {
        match code {
            0 | 1 => Self::Clear,
            2 | 3 => Self::Cloudy,
            45 | 48 => Self::Fog,
            51..=57 => Self::Drizzle,
            61..=67 | 80..=82 => Self::Rain,
            71..=77 | 85..=86 => Self::Snow,
            95..=99 => Self::Thunderstorm,
            _ => Self::Cloudy,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HourlyForecast {
    pub hour_label: String,
    pub temp_c: f32,
    pub condition: WeatherCondition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherSnapshot {
    pub city: String,
    pub temp_c: f32,
    pub feels_like_c: f32,
    pub humidity_pct: u32,
    pub wind_kmh: f32,
    pub condition: WeatherCondition,
    pub hourly: Vec<HourlyForecast>,
}

impl Default for WeatherSnapshot {
    fn default() -> Self {
        Self {
            city: "Locating...".into(),
            temp_c: 22.0,
            feels_like_c: 21.0,
            humidity_pct: 58,
            wind_kmh: 11.0,
            condition: WeatherCondition::Clear,
            hourly: vec![
                HourlyForecast { hour_label: "+1h".into(), temp_c: 22.0, condition: WeatherCondition::Clear },
                HourlyForecast { hour_label: "+2h".into(), temp_c: 21.0, condition: WeatherCondition::Cloudy },
                HourlyForecast { hour_label: "+3h".into(), temp_c: 20.0, condition: WeatherCondition::Cloudy },
                HourlyForecast { hour_label: "+4h".into(), temp_c: 19.0, condition: WeatherCondition::Clear },
            ],
        }
    }
}

/// Fetches real local weather via Open-Meteo (zero API key required).
pub async fn fetch_weather(city_override: &str) -> Result<WeatherSnapshot, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .user_agent("urnav-jarvis/3.0")
        .build()
        .map_err(|e| e.to_string())?;

    let (lat, lon, city) = if !city_override.trim().is_empty() {
        resolve_city(&client, city_override.trim()).await?
    } else {
        resolve_ip_location(&client).await?
    };

    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m&hourly=temperature_2m,weather_code&forecast_days=2&timezone=auto"
    );
    let val: Value = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("weather request failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("invalid weather JSON: {e}"))?;

    let cur = val.get("current").ok_or("missing current weather block")?;
    let temp_c = cur.get("temperature_2m").and_then(|v| v.as_f64()).unwrap_or(20.0) as f32;
    let feels_like_c = cur.get("apparent_temperature").and_then(|v| v.as_f64()).unwrap_or(temp_c as f64) as f32;
    let humidity_pct = cur.get("relative_humidity_2m").and_then(|v| v.as_u64()).unwrap_or(50) as u32;
    let wind_kmh = cur.get("wind_speed_10m").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let wmo = cur.get("weather_code").and_then(|v| v.as_i64()).unwrap_or(0);
    let cur_time = cur.get("time").and_then(|v| v.as_str()).unwrap_or("");
    let condition = WeatherCondition::from_wmo(wmo);

    let hourly = pick_next_four_hours(&val, cur_time);

    Ok(WeatherSnapshot {
        city,
        temp_c,
        feels_like_c,
        humidity_pct,
        wind_kmh,
        condition,
        hourly,
    })
}

/// Selects the next 4 strictly future distinct hourly slots from Open-Meteo's `hourly` arrays,
/// rolling cleanly across midnight when `forecast_days=2` is returned.
pub fn pick_next_four_hours(val: &Value, current_time: &str) -> Vec<HourlyForecast> {
    let mut out = Vec::with_capacity(4);
    let (Some(times), Some(temps), Some(codes)) = (
        val.pointer("/hourly/time").and_then(|v| v.as_array()),
        val.pointer("/hourly/temperature_2m").and_then(|v| v.as_array()),
        val.pointer("/hourly/weather_code").and_then(|v| v.as_array()),
    ) else {
        return out;
    };
    let cur_hour_prefix = if current_time.len() >= 13 {
        &current_time[..13]
    } else {
        ""
    };
    let start_idx = if !cur_hour_prefix.is_empty() {
        times
            .iter()
            .position(|v| v.as_str().is_some_and(|ts| ts.len() >= 13 && &ts[..13] > cur_hour_prefix))
            .unwrap_or(0)
    } else {
        let now_h = chrono::Local::now().format("%H").to_string().parse::<usize>().unwrap_or(12);
        (now_h + 1).min(times.len().saturating_sub(4))
    };

    for idx in start_idx..times.len() {
        if out.len() >= 4 {
            break;
        }
        if let (Some(ts), Some(tp), Some(cd)) = (
            times.get(idx).and_then(|v| v.as_str()),
            temps.get(idx).and_then(|v| v.as_f64()),
            codes.get(idx).and_then(|v| v.as_i64()),
        ) {
            let lbl = ts.split('T').nth(1).unwrap_or(ts).chars().take(5).collect::<String>();
            if out.iter().any(|h: &HourlyForecast| h.hour_label == lbl) {
                continue;
            }
            out.push(HourlyForecast {
                hour_label: lbl,
                temp_c: tp as f32,
                condition: WeatherCondition::from_wmo(cd),
            });
        }
    }
    out
}

async fn resolve_city(client: &reqwest::Client, query: &str) -> Result<(f64, f64, String), String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&format=json",
        url_encode_query(query)
    );
    let val: Value = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("city lookup failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("invalid geocoding JSON: {e}"))?;
    let first = val
        .pointer("/results/0")
        .ok_or_else(|| format!("city '{query}' not found"))?;
    let lat = first.get("latitude").and_then(|v| v.as_f64()).ok_or("missing latitude")?;
    let lon = first.get("longitude").and_then(|v| v.as_f64()).ok_or("missing longitude")?;
    let name = first.get("name").and_then(|v| v.as_str()).unwrap_or(query).to_string();
    Ok((lat, lon, name))
}

async fn resolve_ip_location(client: &reqwest::Client) -> Result<(f64, f64, String), String> {
    if let Ok(resp) = client.get("https://ipapi.co/json/").send().await
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && let (Some(lat), Some(lon)) = (
            v.get("latitude").and_then(|x| x.as_f64()),
            v.get("longitude").and_then(|x| x.as_f64()),
        )
    {
        let city = v.get("city").and_then(|x| x.as_str()).unwrap_or("Local").to_string();
        return Ok((lat, lon, city));
    }

    if let Ok(resp) = client.get("http://ip-api.com/json/").send().await
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && let (Some(lat), Some(lon)) = (
            v.get("lat").and_then(|x| x.as_f64()),
            v.get("lon").and_then(|x| x.as_f64()),
        )
    {
        let city = v.get("city").and_then(|x| x.as_str()).unwrap_or("Local").to_string();
        return Ok((lat, lon, city));
    }

    Err("IP geolocation unavailable — set Weather City in Settings".into())
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_wmo_weather_codes_cleanly() {
        assert_eq!(WeatherCondition::from_wmo(0), WeatherCondition::Clear);
        assert_eq!(WeatherCondition::from_wmo(3), WeatherCondition::Cloudy);
        assert_eq!(WeatherCondition::from_wmo(45), WeatherCondition::Fog);
        assert_eq!(WeatherCondition::from_wmo(53), WeatherCondition::Drizzle);
        assert_eq!(WeatherCondition::from_wmo(63), WeatherCondition::Rain);
        assert_eq!(WeatherCondition::from_wmo(75), WeatherCondition::Snow);
        assert_eq!(WeatherCondition::from_wmo(95), WeatherCondition::Thunderstorm);
    }

    #[test]
    fn picks_four_distinct_future_hours_across_midnight() {
        let val = serde_json::json!({
            "hourly": {
                "time": [
                    "2026-12-25T22:00", "2026-12-25T23:00",
                    "2026-12-26T00:00", "2026-12-26T01:00", "2026-12-26T02:00", "2026-12-26T03:00"
                ],
                "temperature_2m": [15.0, 14.0, 13.0, 12.0, 11.5, 11.0],
                "weather_code": [0, 2, 2, 45, 45, 0]
            }
        });
        let hours = pick_next_four_hours(&val, "2026-12-25T23:44");
        let labels: Vec<&str> = hours.iter().map(|h| h.hour_label.as_str()).collect();
        assert_eq!(labels, vec!["00:00", "01:00", "02:00", "03:00"]);
        assert_eq!(hours[0].temp_c, 13.0);
        assert_eq!(hours[2].condition, WeatherCondition::Fog);
    }
}
