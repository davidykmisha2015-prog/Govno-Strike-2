use crate::discord_config::{
    has_femboy_role, is_guild_configured, resolve_rank, CALLBACK_BIND_ADDR, CLIENT_ID,
    DEFAULT_RANK, DISCORD_API_BASE, DISCORD_AUTHORIZE_URL, DISCORD_CDN_BASE,
    EASTER_EGG_IMAGE_PATH, GUILD_ID, REDIRECT_URI, SCOPES, SESSION_FILE_PATH,
};
use crate::profile::ProfileData;
use crate::settings::load_custom_image;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const OAUTH_TIMEOUT_SECS: u64 = 180;
const HTTP_TIMEOUT_SECS: u64 = 15;

pub struct DiscordAuthPlugin;

impl Plugin for DiscordAuthPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DiscordAuthState>()
            .add_systems(Startup, load_saved_discord_session)
            .add_systems(Update, poll_discord_auth_events);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscordSession {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub avatar_hash: Option<String>,
    pub rank: String,
    pub roles: Vec<String>,
    pub in_guild: bool,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at_unix: u64,
}

enum AuthTaskEvent {
    Progress(String),
    Success {
        session: DiscordSession,
        avatar_png: Option<Vec<u8>>,
        note: String,
        apply_nickname: bool,
    },
    Error(String),
}

#[derive(Resource)]
pub struct DiscordAuthState {
    pub session: Option<DiscordSession>,
    pub busy: bool,
    pub status_msg: String,
    pub easter_egg_image: Option<Handle<Image>>,
    receiver: Option<Mutex<Receiver<AuthTaskEvent>>>,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl Default for DiscordAuthState {
    fn default() -> Self {
        Self {
            session: None,
            busy: false,
            status_msg: String::new(),
            easter_egg_image: None,
            receiver: None,
            cancel_flag: None,
        }
    }
}

impl DiscordAuthState {
    pub fn is_logged_in(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_femboy_easter_egg(&self) -> bool {
        self.session
            .as_ref()
            .map(|s| s.in_guild && has_femboy_role(&s.roles))
            .unwrap_or(false)
    }

    pub fn current_rank(&self) -> &str {
        self.session
            .as_ref()
            .map(|s| s.rank.as_str())
            .unwrap_or(DEFAULT_RANK)
    }

    pub fn display_handle(&self) -> Option<String> {
        self.session.as_ref().map(|s| {
            if s.display_name.eq_ignore_ascii_case(&s.username) {
                format!("@{}", s.username)
            } else {
                format!("{} (@{})", s.display_name, s.username)
            }
        })
    }

    pub fn cancel_active(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        self.receiver = None;
        self.busy = false;
    }

    /// Запускає Discord OAuth2 PKCE flow у фоновому потоці без блокування рендеру.
    pub fn start_login(&mut self) {
        if self.busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();

        self.busy = true;
        self.status_msg = "Відкриваю Discord у браузері...".into();
        self.cancel_flag = Some(cancel);
        self.receiver = Some(Mutex::new(rx));

        std::thread::spawn(move || {
            let result = run_pkce_login_flow(&tx, &cancel_worker);
            match result {
                Ok((session, avatar_png, note)) => {
                    let _ = tx.send(AuthTaskEvent::Success {
                        session,
                        avatar_png,
                        note,
                        apply_nickname: true,
                    });
                }
                Err(err) => {
                    warn!("Discord OAuth2 login error: {}", err);
                    let _ = tx.send(AuthTaskEvent::Error(err));
                }
            }
        });
    }

    /// Перевіряє актуальні ролі та ранг на сервері за збереженим `access_token`.
    pub fn refresh_rank(&mut self) {
        if self.busy {
            return;
        }
        let Some(existing) = self.session.clone() else {
            self.status_msg = "Спочатку увійди через Discord".into();
            return;
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.busy = true;
        self.status_msg = "Оновлюю ранг із Discord-сервера...".into();
        self.cancel_flag = Some(cancel);
        self.receiver = Some(Mutex::new(rx));

        std::thread::spawn(move || {
            match sync_profile_and_rank(
                &existing.access_token,
                existing.refresh_token.clone(),
                existing.expires_at_unix,
            ) {
                Ok((session, avatar_png, note)) => {
                    let _ = tx.send(AuthTaskEvent::Success {
                        session,
                        avatar_png,
                        note,
                        apply_nickname: false,
                    });
                }
                Err(err) => {
                    warn!("Discord rank refresh error: {}", err);
                    let _ = tx.send(AuthTaskEvent::Error(err));
                }
            }
        });
    }

    pub fn logout(&mut self) {
        self.cancel_active();
        self.session = None;
        if let Err(err) = remove_saved_session() {
            warn!("Failed to remove saved Discord session: {}", err);
        }
        self.status_msg = "Вихід із Discord виконано".into();
    }
}

fn try_load_easter_egg_image(images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let path = Path::new(EASTER_EGG_IMAGE_PATH);
    if !path.exists() {
        return None;
    }
    match load_custom_image(path) {
        Ok(img) => Some(images.add(img)),
        Err(err) => {
            warn!("Failed to load {}: {}", EASTER_EGG_IMAGE_PATH, err);
            None
        }
    }
}

fn load_saved_discord_session(
    mut auth: ResMut<DiscordAuthState>,
    mut images: ResMut<Assets<Image>>,
) {
    auth.easter_egg_image = try_load_easter_egg_image(&mut images);

    let path = Path::new(SESSION_FILE_PATH);
    if !path.exists() {
        return;
    }
    match read_saved_session(path) {
        Ok(mut session) => {
            // Перераховуємо ранг на випадок, якщо список ролей або GUILD_ID змінились
            if is_guild_configured() && session.in_guild {
                session.rank = resolve_rank(&session.roles).to_string();
            } else if !is_guild_configured() {
                session.rank = DEFAULT_RANK.to_string();
            }
            let rank = session.rank.clone();
            let user = session.display_name.clone();
            auth.session = Some(session);
            auth.status_msg = format!("Сесію відновлено: {}  |  Ранг: {}", user, rank);
        }
        Err(err) => {
            warn!("Ignoring unreadable Discord session file: {}", err);
        }
    }
}

fn poll_discord_auth_events(
    mut auth: ResMut<DiscordAuthState>,
    mut profile: ResMut<ProfileData>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut events = Vec::new();
    let mut disconnected = false;

    if let Some(ref rx_mutex) = auth.receiver {
        if let Ok(rx) = rx_mutex.lock() {
            loop {
                match rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
    } else {
        return;
    }

    for ev in events {
        match ev {
            AuthTaskEvent::Progress(msg) => {
                auth.status_msg = msg;
            }
            AuthTaskEvent::Success {
                session,
                avatar_png,
                note,
                apply_nickname,
            } => {
                auth.busy = false;
                auth.receiver = None;
                auth.cancel_flag = None;

                if apply_nickname {
                    let nick: String = session
                        .display_name
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(crate::profile::MAX_NICKNAME_CHARS)
                        .collect();
                    if !nick.trim().is_empty() {
                        profile.nickname = nick;
                    }
                }

                if let Some(bytes) = avatar_png {
                    let cached_avatar = Path::new("configs/discord_avatar.png");
                    let _ = std::fs::create_dir_all("configs");
                    let saved_ok = std::fs::write(cached_avatar, &bytes).is_ok();
                    if let Ok(img) = Image::from_buffer(
                        &bytes,
                        ImageType::Extension("png"),
                        CompressedImageFormats::NONE,
                        true,
                        ImageSampler::Default,
                        RenderAssetUsages::RENDER_WORLD,
                    ) {
                        profile.avatar = images.add(img);
                        profile.avatar_label = format!("Discord ({})", session.username);
                        if saved_ok {
                            profile.avatar_path = Some(cached_avatar.to_path_buf());
                        }
                    }
                }

                if auth.easter_egg_image.is_none() {
                    auth.easter_egg_image = try_load_easter_egg_image(&mut images);
                }

                auth.status_msg = note;
                auth.session = Some(session);
            }
            AuthTaskEvent::Error(err) => {
                auth.busy = false;
                auth.receiver = None;
                auth.cancel_flag = None;
                auth.status_msg = format!("Помилка: {}", err);
            }
        }
    }

    if disconnected && auth.busy {
        auth.busy = false;
        auth.receiver = None;
        auth.cancel_flag = None;
    }
}

// =========================================================================
// PKCE + OAUTH2 + DISCORD API v10 (усе без unwrap/expect)
// =========================================================================

struct PkcePair {
    verifier: String,
    challenge: String,
    state: String,
}

fn generate_pkce() -> Result<PkcePair, String> {
    let mut verifier_bytes = [0u8; 32];
    getrandom::getrandom(&mut verifier_bytes)
        .map_err(|e| format!("не вдалося згенерувати PKCE-ентропію ({})", e))?;
    let verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);

    let mut state_bytes = [0u8; 16];
    getrandom::getrandom(&mut state_bytes)
        .map_err(|e| format!("не вдалося згенерувати state ({})", e))?;
    let state = URL_SAFE_NO_PAD.encode(state_bytes);

    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);

    Ok(PkcePair {
        verifier,
        challenge,
        state,
    })
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h1), Some(h2)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h1 << 4) | h2);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn build_authorize_url(pkce: &PkcePair) -> String {
    format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        DISCORD_AUTHORIZE_URL,
        percent_encode(CLIENT_ID),
        percent_encode(REDIRECT_URI),
        percent_encode(SCOPES),
        percent_encode(&pkce.state),
        percent_encode(&pkce.challenge),
    )
}

fn open_browser_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(url).spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(url).spawn();

    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();

    spawn_res
        .map(|_| ())
        .map_err(|e| format!("не вдалося відкрити браузер ({})", e))
}

fn run_pkce_login_flow(
    tx: &mpsc::Sender<AuthTaskEvent>,
    cancel: &AtomicBool,
) -> Result<(DiscordSession, Option<Vec<u8>>, String), String> {
    let pkce = generate_pkce()?;

    // Спочатку піднімаємо локальний listener, щоб браузер гарантовано потрапив на відкритий порт
    let listener = TcpListener::bind(CALLBACK_BIND_ADDR).map_err(|e| {
        format!(
            "порт {} зайнятий або недоступний ({})",
            CALLBACK_BIND_ADDR, e
        )
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("помилка налаштування сокета ({})", e))?;

    let auth_url = build_authorize_url(&pkce);
    open_browser_url(&auth_url)?;
    let _ = tx.send(AuthTaskEvent::Progress(
        "Очікую підтвердження входу в браузері (localhost:8080)...".into(),
    ));

    let code = wait_for_oauth_callback(&listener, &pkce.state, cancel)?;
    drop(listener);

    let _ = tx.send(AuthTaskEvent::Progress(
        "Отримую токен і синхронізую ранг у Discord...".into(),
    ));

    let token = exchange_code_for_token(&code, &pkce.verifier)?;
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let expires_at = now_unix.saturating_add(token.expires_in);

    sync_profile_and_rank(&token.access_token, token.refresh_token, expires_at)
}

enum CallbackParse {
    Ignore,
    Code(String),
    OAuthError(String),
}

fn parse_callback_request(request_line: &str, expected_state: &str) -> CallbackParse {
    let mut parts = request_line.split_whitespace();
    let _method = parts.next();
    let Some(target) = parts.next() else {
        return CallbackParse::Ignore;
    };

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    if path != "/callback" {
        return CallbackParse::Ignore;
    }

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut oauth_error: Option<String> = None;

    for pair in query.split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            let val = percent_decode(v);
            match k {
                "code" => code = Some(val),
                "state" => state = Some(val),
                "error" => oauth_error = Some(val),
                _ => {}
            }
        }
    }

    if let Some(err) = oauth_error {
        return CallbackParse::OAuthError(format!("Discord відхилив вхід ({})", err));
    }
    if state.as_deref() != Some(expected_state) {
        return CallbackParse::OAuthError("невідповідний state (можлива підміна запиту)".into());
    }
    match code {
        Some(c) if !c.is_empty() => CallbackParse::Code(c),
        _ => CallbackParse::OAuthError("у callback відсутній код авторизації".into()),
    }
}

fn send_http_html(stream: &mut TcpStream, status: &str, body_html: &str) {
    let response = format!(
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        body_html.len(),
        body_html
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn wait_for_oauth_callback(
    listener: &TcpListener,
    expected_state: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(OAUTH_TIMEOUT_SECS);

    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("вхід скасовано".into());
        }
        if Instant::now() >= deadline {
            return Err("вийшов час очікування відповіді від Discord (3 хв)".into());
        }

        match listener.accept() {
            Ok((mut stream, _addr)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

                let mut buf = [0u8; 4096];
                let n = match stream.read(&mut buf) {
                    Ok(n) if n > 0 => n,
                    _ => continue,
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");

                match parse_callback_request(first_line, expected_state) {
                    CallbackParse::Ignore => {
                        send_http_html(
                            &mut stream,
                            "404 Not Found",
                            "<html><body>Not Found</body></html>",
                        );
                    }
                    CallbackParse::Code(code) => {
                        let html = "<!doctype html><html><head><meta charset='utf-8'><title>Govno-Strike 2</title>\
                            <style>body{background:#1e2128;color:#f3f5f8;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0}\
                            .card{background:#2b2f3a;padding:28px 36px;border-radius:10px;border:2px solid #5865F2;text-align:center;max-width:420px}\
                            h2{margin:0 0 10px;color:#57F287}p{margin:0;color:#cfd6e4;line-height:1.5}</style></head>\
                            <body><div class='card'><h2>Вхід у Govno-Strike 2 виконано!</h2>\
                            <p>Авторизація Discord пройшла успішно. Можеш закрити цю вкладку й повернутися в гру.</p></div></body></html>";
                        send_http_html(&mut stream, "200 OK", html);
                        return Ok(code);
                    }
                    CallbackParse::OAuthError(msg) => {
                        let html = "<!doctype html><html><head><meta charset='utf-8'><title>Govno-Strike 2</title>\
                            <style>body{background:#1e2128;color:#f3f5f8;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0}\
                            .card{background:#2b2f3a;padding:28px 36px;border-radius:10px;border:2px solid #ED4245;text-align:center;max-width:420px}\
                            h2{margin:0 0 10px;color:#ED4245}p{margin:0;color:#cfd6e4}</style></head>\
                            <body><div class='card'><h2>Вхід не завершено</h2>\
                            <p>Повернися у вікно Govno-Strike 2 та спробуй ще раз.</p></div></body></html>";
                        send_http_html(&mut stream, "400 Bad Request", html);
                        return Err(msg);
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                return Err(format!("помилка локального callback-сокета ({})", e));
            }
        }
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: u64,
}

#[derive(Deserialize)]
struct DiscordErrorBody {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Deserialize)]
struct DiscordUserResponse {
    id: String,
    username: String,
    #[serde(default)]
    global_name: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
}

#[derive(Deserialize)]
struct GuildMemberResponse {
    #[serde(default)]
    roles: Vec<String>,
}

fn make_http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .timeout_read(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .timeout_write(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .user_agent("Govno-Strike-2/0.1 (Discord PKCE Client)")
        .build()
}

fn format_ureq_error(context: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            if let Ok(parsed) = serde_json::from_str::<DiscordErrorBody>(&body) {
                let detail = parsed
                    .error_description
                    .or(parsed.message)
                    .or(parsed.error)
                    .unwrap_or_else(|| format!("HTTP {}", code));
                format!("{} (HTTP {}: {})", context, code, detail)
            } else {
                format!("{} (HTTP {})", context, code)
            }
        }
        ureq::Error::Transport(t) => format!("{} (мережа: {})", context, t),
    }
}

fn exchange_code_for_token(code: &str, code_verifier: &str) -> Result<TokenResponse, String> {
    let agent = make_http_agent();
    let url = format!("{}/oauth2/token", DISCORD_API_BASE);
    let resp = agent
        .post(&url)
        .send_form(&[
            ("client_id", CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", code_verifier),
        ])
        .map_err(|e| format_ureq_error("не вдалося обміняти код на токен", e))?;

    resp.into_json::<TokenResponse>()
        .map_err(|e| format!("некоректний JSON токена від Discord ({})", e))
}

fn fetch_discord_user(agent: &ureq::Agent, access_token: &str) -> Result<DiscordUserResponse, String> {
    let url = format!("{}/users/@me", DISCORD_API_BASE);
    let resp = agent
        .get(&url)
        .set("Authorization", &format!("Bearer {}", access_token))
        .call()
        .map_err(|e| format_ureq_error("не вдалося отримати профіль Discord", e))?;

    resp.into_json::<DiscordUserResponse>()
        .map_err(|e| format!("некоректний JSON профілю Discord ({})", e))
}

enum GuildRolesFetch {
    NotConfigured,
    NotInGuild,
    Roles(Vec<String>),
}

fn fetch_guild_member_roles(
    agent: &ureq::Agent,
    access_token: &str,
) -> Result<GuildRolesFetch, String> {
    if !is_guild_configured() {
        return Ok(GuildRolesFetch::NotConfigured);
    }

    let url = format!("{}/users/@me/guilds/{}/member", DISCORD_API_BASE, GUILD_ID);
    match agent
        .get(&url)
        .set("Authorization", &format!("Bearer {}", access_token))
        .call()
    {
        Ok(resp) => {
            let member = resp
                .into_json::<GuildMemberResponse>()
                .map_err(|e| format!("некоректний JSON ролей сервера ({})", e))?;
            Ok(GuildRolesFetch::Roles(member.roles))
        }
        Err(ureq::Error::Status(404, _)) => Ok(GuildRolesFetch::NotInGuild),
        Err(e) => Err(format_ureq_error("не вдалося перевірити ролі на сервері", e)),
    }
}

fn fetch_avatar_png(agent: &ureq::Agent, user_id: &str, avatar_hash: &str) -> Option<Vec<u8>> {
    let url = format!(
        "{}/avatars/{}/{}.png?size=128",
        DISCORD_CDN_BASE, user_id, avatar_hash
    );
    let resp = agent.get(&url).call().ok()?;
    let mut bytes = Vec::new();
    resp.into_reader().take(2 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

fn sync_profile_and_rank(
    access_token: &str,
    refresh_token: Option<String>,
    expires_at_unix: u64,
) -> Result<(DiscordSession, Option<Vec<u8>>, String), String> {
    let agent = make_http_agent();
    let user = fetch_discord_user(&agent, access_token)?;
    let display_name = user
        .global_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| user.username.clone());

    let (roles, in_guild, rank, note) = match fetch_guild_member_roles(&agent, access_token)? {
        GuildRolesFetch::NotConfigured => (
            Vec::new(),
            false,
            DEFAULT_RANK.to_string(),
            format!(
                "Вхід: {} | Ранг: {} (вкажи GUILD_ID у discord_config.rs)",
                display_name, DEFAULT_RANK
            ),
        ),
        GuildRolesFetch::NotInGuild => (
            Vec::new(),
            false,
            DEFAULT_RANK.to_string(),
            format!(
                "Вхід: {} | Ранг: {} (тебе немає на Discord-сервері)",
                display_name, DEFAULT_RANK
            ),
        ),
        GuildRolesFetch::Roles(roles) => {
            let resolved = resolve_rank(&roles).to_string();
            let note = format!("Синхронізовано: {}  |  Ранг: {}", display_name, resolved);
            (roles, true, resolved, note)
        }
    };

    let avatar_png = user
        .avatar
        .as_deref()
        .and_then(|hash| fetch_avatar_png(&agent, &user.id, hash));

    let session = DiscordSession {
        user_id: user.id,
        username: user.username,
        display_name,
        avatar_hash: user.avatar,
        rank,
        roles,
        in_guild,
        access_token: access_token.to_string(),
        refresh_token,
        expires_at_unix,
    };

    save_session_to_disk(Path::new(SESSION_FILE_PATH), &session)?;
    Ok((session, avatar_png, note))
}

fn save_session_to_disk(path: &Path, session: &DiscordSession) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("не вдалося створити папку сесії ({})", e))?;
        }
    }
    let json = serde_json::to_string_pretty(session)
        .map_err(|e| format!("не вдалося серіалізувати сесію ({})", e))?;
    std::fs::write(path, json).map_err(|e| format!("не вдалося зберегти сесію ({})", e))
}

fn read_saved_session(path: &Path) -> Result<DiscordSession, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("не вдалося прочитати сесію ({})", e))?;
    serde_json::from_str(&raw).map_err(|e| format!("пошкоджений JSON сесії ({})", e))
}

fn remove_saved_session() -> Result<(), String> {
    let path = Path::new(SESSION_FILE_PATH);
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| format!("не вдалося видалити сесію ({})", e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_pair_is_valid_rfc7636_s256() {
        let pkce = generate_pkce().expect("pkce generation should succeed");
        assert!(pkce.verifier.len() >= 43 && pkce.verifier.len() <= 128);
        assert!(pkce
            .verifier
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(pkce.verifier.as_bytes()));
        assert_eq!(pkce.challenge, expected);

        let url = build_authorize_url(&pkce);
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(CLIENT_ID));
        assert!(url.contains("guilds.members.read"));
    }

    #[test]
    fn callback_query_parser_handles_code_state_and_errors() {
        match parse_callback_request("GET /favicon.ico HTTP/1.1", "st123") {
            CallbackParse::Ignore => {}
            _ => panic!("favicon should be ignored"),
        }
        match parse_callback_request("GET /callback?code=abc123&state=st123 HTTP/1.1", "st123") {
            CallbackParse::Code(c) => assert_eq!(c, "abc123"),
            _ => panic!("valid callback must yield code"),
        }
        match parse_callback_request("GET /callback?code=abc123&state=wrong HTTP/1.1", "st123") {
            CallbackParse::OAuthError(_) => {}
            _ => panic!("mismatched state must error"),
        }
        match parse_callback_request("GET /callback?error=access_denied HTTP/1.1", "st123") {
            CallbackParse::OAuthError(e) => assert!(e.contains("access_denied")),
            _ => panic!("oauth error must error"),
        }
    }

    #[test]
    fn discord_session_json_roundtrip() {
        let s = DiscordSession {
            user_id: "12345".into(),
            username: "misha".into(),
            display_name: "Міша".into(),
            avatar_hash: Some("hash123".into()),
            rank: "<HD1>".into(),
            roles: vec!["1582482070553366629".into()],
            in_guild: true,
            access_token: "tok".into(),
            refresh_token: Some("ref".into()),
            expires_at_unix: 1_900_000_000,
        };
        let raw = serde_json::to_string(&s).expect("serialize");
        let parsed: DiscordSession = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(parsed, s);
    }
}
