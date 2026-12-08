//! The "Pair a device" page, served on the loopback listener at `/pair` and opened from the tray.
//! Shows a QR of `http://<lan-ip>:<port>/#pair=<code>[&fp=<key fingerprint>&id=<host id>&tls=<port>]`
//! (the app pins `fp` and talks TLS; a browser opening the link uses only `pair`), the code
//! itself, and the LAN URL; polls
//! `/api/pair-code` and reloads when the code is used or expires.
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use std::net::Ipv4Addr;

/// What the page shows.
pub struct PairInfo<'a> {
    pub code: &'a str,
    pub expires_in_s: u64,
    /// LAN addresses, best first (see [`crate::mdns::lan_ips`]). Empty → 127.0.0.1 with a warning.
    pub ips: &'a [Ipv4Addr],
    pub lan_port: u16,
    /// TLS listener details for the app (M2c); `None` = no TLS, the QR carries only the code.
    pub secure: Option<&'a crate::tls::Secure>,
}

/// The QR's link: `{base}/#pair=<code>` plus `&fp=…&id=…&tls=…` when TLS is up. All values are
/// URL-safe as they are (digits, base64url).
pub fn pair_link(base: &str, code: &str, secure: Option<&crate::tls::Secure>) -> String {
    match secure {
        Some(s) => format!("{base}/#pair={code}&fp={}&id={}&tls={}", s.fp, s.id, s.tls_port),
        None => format!("{base}/#pair={code}"),
    }
}

/// QR code for `data` as an inline SVG (black on white, with quiet zone).
pub fn qr_svg(data: &str) -> String {
    match QrCode::with_error_correction_level(data, EcLevel::M) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(280, 280)
            .dark_color(svg::Color("#0b0b10"))
            .light_color(svg::Color("#ffffff"))
            .quiet_zone(true)
            .build(),
        Err(e) => format!("<p>QR error: {e}</p>"),
    }
}

/// `/assets/<file>` of the embedded Plus Jakarta Sans woff2 for `weight`, if present.
fn font_url(weight: u16) -> Option<String> {
    let prefix = format!("assets/plus-jakarta-sans-latin-{weight}-normal-");
    crate::embed::names().find(|n| n.starts_with(&prefix) && n.ends_with(".woff2")).map(|n| format!("/{n}"))
}

fn font_faces() -> String {
    [400u16, 600, 700, 800]
        .iter()
        .filter_map(|w| {
            font_url(*w).map(|u| {
                format!("@font-face{{font-family:'Plus Jakarta Sans';font-weight:{w};font-display:swap;src:url('{u}') format('woff2')}}")
            })
        })
        .collect()
}

pub fn render(info: &PairInfo) -> String {
    let ip = info.ips.first().copied().unwrap_or(Ipv4Addr::LOCALHOST);
    let base = format!("http://{ip}:{}", info.lan_port);
    let url = pair_link(&base, info.code, info.secure);
    let warning = if info.ips.is_empty() {
        r#"<div class="warn">No network connection found, so this QR only works on this PC. Connect the PC to the same Wi-Fi as your phone, then reopen this page.</div>"#.to_string()
    } else {
        String::new()
    };
    let others: Vec<String> = info.ips.iter().skip(1).map(|ip| format!("http://{ip}:{}", info.lan_port)).collect();
    let others = if others.is_empty() {
        String::new()
    } else {
        format!(r#"<p class="alt">Not connecting? Try <span>{}</span></p>"#, others.join("</span> or <span>"))
    };
    let (a, b) = info.code.split_at(info.code.len().min(3));
    TEMPLATE
        .replace("{{FONTS}}", &font_faces())
        .replace("{{QR}}", &qr_svg(&url))
        .replace("{{WARN}}", &warning)
        .replace("{{URL}}", &url)
        .replace("{{BASE}}", &base)
        .replace("{{OTHERS}}", &others)
        .replace("{{CODE_A}}", a)
        .replace("{{CODE_B}}", b)
        .replace("{{CODE}}", info.code)
        .replace("{{EXPIRES}}", &info.expires_in_s.to_string())
        .replace("{{TTL}}", &crate::pairing::CODE_TTL.as_secs().to_string())
}

const TEMPLATE: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<title>Pair a device · Tessel</title>
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect x='2' y='2' width='12.5' height='12.5' rx='3.5' fill='%237c5cff'/%3E%3Crect x='17.5' y='2' width='12.5' height='12.5' rx='3.5' fill='%23444'/%3E%3Crect x='2' y='17.5' width='12.5' height='12.5' rx='3.5' fill='%23444'/%3E%3Crect x='17.5' y='17.5' width='12.5' height='12.5' rx='3.5' fill='%23777'/%3E%3C/svg%3E">
<style>
{{FONTS}}
:root{--accent:#7c5cff;--bg:#060608;--surface:rgb(255 255 255/.045);--line:rgb(255 255 255/.075);--text:#f3f3f6;--muted:rgb(243 243 246/.58);--faint:rgb(243 243 246/.34);--warn:#ffb547;--ok:#38d996;
--accent-glow:color-mix(in oklab,var(--accent) 55%,transparent);--accent-ink:color-mix(in oklab,var(--accent) 70%,white)}
*{box-sizing:border-box}
html,body{margin:0;min-height:100%;background:var(--bg);color:var(--text);font-family:'Plus Jakarta Sans',system-ui,sans-serif;-webkit-font-smoothing:antialiased}
body{display:grid;place-items:center;min-height:100vh;padding:48px 24px;
background:radial-gradient(1200px 600px at 20% -10%,color-mix(in oklab,var(--accent) 16%,transparent),transparent 60%),var(--bg)}
main{width:min(980px,100%);display:grid;grid-template-columns:auto 1fr;gap:56px;align-items:center;
padding:48px;border:1px solid var(--line);border-radius:28px;background:var(--surface);box-shadow:0 40px 120px -40px rgb(0 0 0/.8)}
.qr{position:relative;padding:18px;border-radius:22px;background:#fff;box-shadow:0 0 0 1px color-mix(in oklab,var(--accent) 60%,transparent),0 0 60px -10px var(--accent-glow)}
.qr svg{display:block;width:300px;height:300px}
.brand{display:flex;align-items:center;gap:10px;color:var(--muted);font-weight:600;font-size:15px;letter-spacing:.02em}
.brand svg{width:22px;height:22px}
h1{margin:14px 0 6px;font-size:34px;font-weight:800;letter-spacing:-.02em}
.lead{margin:0 0 28px;color:var(--muted);font-size:16px;line-height:1.55}
.code{display:flex;gap:18px;font-size:64px;font-weight:800;letter-spacing:.08em;font-variant-numeric:tabular-nums;line-height:1}
.code span:last-child{color:var(--accent-ink)}
.timer{margin-top:16px;display:flex;align-items:center;gap:12px;color:var(--faint);font-size:14px;font-variant-numeric:tabular-nums}
.bar{flex:0 0 160px;height:4px;border-radius:4px;background:var(--line);overflow:hidden}
.bar i{display:block;height:100%;background:var(--accent);transition:width 1s linear}
ol{margin:28px 0 0;padding:0;list-style:none;display:grid;gap:12px;color:var(--muted);font-size:15px;line-height:1.5}
ol li{display:grid;grid-template-columns:28px 1fr;align-items:start}
ol b{display:inline-grid;place-items:center;width:20px;height:20px;border-radius:6px;background:color-mix(in oklab,var(--accent) 22%,transparent);color:var(--accent-ink);font-size:12px;margin-top:1px}
.url{color:var(--text);font-weight:600;user-select:all}
.alt{margin:16px 0 0;color:var(--faint);font-size:13px}.alt span{color:var(--muted);user-select:all}
.warn{margin:0 0 24px;padding:12px 16px;border-radius:12px;border:1px solid color-mix(in oklab,var(--warn) 45%,transparent);background:color-mix(in oklab,var(--warn) 10%,transparent);color:var(--warn);font-size:14px;line-height:1.5}
.down main{opacity:.35;filter:grayscale(1)}
#down{display:none;position:fixed;top:24px;left:50%;transform:translateX(-50%);padding:10px 18px;border-radius:999px;background:#1a1a22;border:1px solid var(--line);color:var(--muted);font-size:14px}
.down #down{display:block}
@media (max-width:820px){main{grid-template-columns:1fr;justify-items:center;text-align:center;padding:32px;gap:32px}.code{justify-content:center}.timer{justify-content:center}ol li{text-align:left}}
</style>
</head>
<body>
<div id="down">Tessel is not running</div>
<main>
  <div class="qr" aria-label="QR code to pair" data-url="{{URL}}">{{QR}}</div>
  <section>
    <div class="brand"><svg viewBox="0 0 32 32"><rect x="2" y="2" width="12.5" height="12.5" rx="3.5" fill="#7c5cff"/><rect x="17.5" y="2" width="12.5" height="12.5" rx="3.5" fill="#444"/><rect x="2" y="17.5" width="12.5" height="12.5" rx="3.5" fill="#444"/><rect x="17.5" y="17.5" width="12.5" height="12.5" rx="3.5" fill="#777"/></svg>Tessel</div>
    <h1>Pair a device</h1>
    <p class="lead">Scan the code with your phone's camera. It opens your deck and pairs on its own.</p>
    {{WARN}}
    <div class="code" aria-label="Pair code {{CODE}}"><span>{{CODE_A}}</span><span>{{CODE_B}}</span></div>
    <div class="timer"><div class="bar"><i id="bar"></i></div><span id="left"></span></div>
    <ol>
      <li><b>1</b><span>Connect the phone to the same Wi-Fi as this PC.</span></li>
      <li><b>2</b><span>Scan the QR, or open <span class="url">{{BASE}}</span> and type the code.</span></li>
      <li><b>3</b><span>If Windows asks, allow Tessel on <b style="all:unset;color:var(--text)">private networks</b>.</span></li>
    </ol>
    {{OTHERS}}
  </section>
</main>
<script>
const CODE = "{{CODE}}", TTL = {{TTL}};
let left = {{EXPIRES}};
const fmt = s => Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
function tick() {
  document.getElementById("left").textContent = left > 0 ? "expires in " + fmt(left) : "refreshing…";
  document.getElementById("bar").style.width = Math.max(0, Math.min(100, left / TTL * 100)) + "%";
}
tick();
setInterval(() => { left = Math.max(0, left - 1); tick(); }, 1000);
async function poll() {
  try {
    const r = await fetch("/api/pair-code", { cache: "no-store" });
    const j = await r.json();
    document.body.classList.remove("down");
    if (j.code !== CODE) { location.reload(); return; }
    left = j.expires_in_s;
  } catch { document.body.classList.add("down"); }
}
setInterval(poll, 2000);
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_is_svg() {
        let s = qr_svg("http://192.168.1.5:7420/#pair=123456");
        assert!(s.contains("<svg") && s.contains("#0b0b10"));
    }

    #[test]
    fn page_uses_first_ip() {
        let ips = [Ipv4Addr::new(192, 168, 1, 5), Ipv4Addr::new(10, 0, 0, 2)];
        let html = render(&PairInfo { code: "123456", expires_in_s: 290, ips: &ips, lan_port: 7420, secure: None });
        assert!(html.contains("http://192.168.1.5:7420"));
        assert!(html.contains("<span>123</span><span>456</span>"));
        assert!(html.contains("http://10.0.0.2:7420")); // alternative
        assert!(html.contains("let left = 290;"));
        assert!(!html.contains("{{"), "unfilled placeholder");
        assert!(!html.contains("No network connection"));
    }

    #[test]
    fn no_network_falls_back_to_localhost_with_warning() {
        let html = render(&PairInfo { code: "000111", expires_in_s: 1, ips: &[], lan_port: 7420, secure: None });
        assert!(html.contains("http://127.0.0.1:7420"));
        assert!(html.contains("No network connection"));
    }

    #[test]
    fn qr_link_carries_fingerprint_id_and_tls_port() {
        let sec = crate::tls::Secure { fp: "A".repeat(43), id: "host-id_123".into(), tls_port: 7443 };
        let ips = [Ipv4Addr::new(192, 168, 1, 5)];
        let html = render(&PairInfo { code: "123456", expires_in_s: 290, ips: &ips, lan_port: 7420, secure: Some(&sec) });
        let link = format!("http://192.168.1.5:7420/#pair=123456&fp={}&id=host-id_123&tls=7443", "A".repeat(43));
        assert!(html.contains(&format!("data-url=\"{link}\"")), "QR link missing");
        // Without TLS the link is unchanged from M2 (browsers and old apps).
        assert_eq!(pair_link("http://x:7420", "123456", None), "http://x:7420/#pair=123456");
    }
}
