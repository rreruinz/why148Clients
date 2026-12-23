#![windows_subsystem = "windows"]

use serde_json::{json, Value};
use std::{borrow::Cow, fs::OpenOptions, io::{Read, Write}, thread, time::Duration};
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, window::{Icon, WindowBuilder}};
use wry::{http::{Request, Response}, WebViewBuilder};

// Asks the running Discord app who is signed in, over its official local RPC pipe.
fn discord_user(id: &str) -> Value {
    if id.is_empty() {
        return json!({"error": "Add your app ID"});
    }
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        let Ok(mut pipe) = OpenOptions::new().read(true).write(true).open(path) else { continue };
        let body = json!({"v": 1, "client_id": id}).to_string();
        let mut frame = 0u32.to_le_bytes().to_vec();
        frame.extend((body.len() as u32).to_le_bytes());
        frame.extend(body.bytes());
        let mut head = [0u8; 8];
        if pipe.write_all(&frame).is_err() || pipe.read_exact(&mut head).is_err() { continue }
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if size > 65536 { continue }
        let mut data = vec![0; size];
        if pipe.read_exact(&mut data).is_err() { continue }
        let reply: Value = serde_json::from_slice(&data).unwrap_or_default();
        let user = &reply["data"]["user"];
        let Some(username) = user["username"].as_str() else { return json!({"error": "Check your app ID"}) };
        let avatar = user["avatar"].as_str().map(|a| {
            format!("https://cdn.discordapp.com/avatars/{}/{a}.png?size=128", user["id"].as_str().unwrap_or(""))
        });
        return json!({"name": user["global_name"].as_str().unwrap_or(username), "username": username, "avatar": avatar});
    }
    json!({"error": "Open Discord"})
}

// Puts the SVG files from assets/icons into the page.
fn page() -> String {
    let icons = json!({
        "home": include_str!("../assets/icons/home.svg"),
        "roblox": include_str!("../assets/icons/roblox.svg"),
        "discord": include_str!("../assets/icons/discord.svg"),
        "preferences": include_str!("../assets/icons/preferences.svg"),
    });
    include_str!("ui.html").replace("/*ICONS*/", &icons.to_string())
}

fn window_icon() -> Option<Icon> {
    let dir = ico::IconDir::read(std::io::Cursor::new(include_bytes!("../assets/icon.ico"))).ok()?;
    let image = dir.entries().iter().find(|e| e.width() == 64)?.decode().ok()?;
    Icon::from_rgba(image.rgba_data().to_vec(), 64, 64).ok()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Why148 Client")
        .with_inner_size(LogicalSize::new(1280.0, 780.0))
        .with_min_inner_size(LogicalSize::new(960.0, 600.0))
        .with_window_icon(window_icon())
        .build(&event_loop)?;

    let builder = WebViewBuilder::new()
        .with_custom_protocol("why".into(), |_, _| {
            Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .body(Cow::Owned(page().into_bytes()))
                .unwrap()
        })
        .with_url("why://localhost")
        .with_ipc_handler(move |req: Request<String>| {
            let msg = req.body().clone();
            let proxy = proxy.clone();
            thread::spawn(move || match msg.as_str() {
                "user" => {
                    let user = discord_user(option_env!("DISCORD_CLIENT_ID").unwrap_or(""));
                    if user["error"].is_string() { thread::sleep(Duration::from_secs(3)) }
                    let _ = proxy.send_event(format!("setUser({user})"));
                }
                "roblox" | "discord" => {
                    let text = if open::that(format!("{msg}://")).is_ok() { "Opening..." } else { "Couldn't open it. Check that it's installed." };
                    let _ = proxy.send_event(format!("say({})", json!(text)));
                }
                _ => {}
            });
        });

    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap())?
    };

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(js) => { let _ = webview.evaluate_script(&js); }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    })
}
