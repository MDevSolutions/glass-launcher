//! Pure-logic tests: crash diagnosis, RAM recommendation, server addresses and ping.
use glass_launcher::crash::{analyze_text, recommend_ram, Env};
use glass_launcher::servers;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn env() -> Env {
    Env { ram_mb: 2048, total_ram_mb: 16384, java_major: 17, mc: "1.20.1".into(), loader: Some("fabric".into()), mods: vec![("sodium-fabric-0.5.jar".into(), "Sodium".into()), ("badmod-1.0.jar".into(), "Bad Mod".into())], custom_java_args: true }
}

fn ids(r: &glass_launcher::crash::Report) -> Vec<String> {
    r.findings.iter().map(|f| f.id.clone()).collect()
}

#[test]
fn crash_missing_fabric_api() {
    let log = "net.fabricmc.loader.impl.FormattedException: Incompatible mod set!\n\t - Mod 'Sodium Extra' (sodium-extra) 0.5.0 requires any version of mod 'fabric-api', which is missing!\n";
    let r = analyze_text(log, "", Some(1), &env());
    assert!(ids(&r).contains(&"missing-dep".to_string()), "{:?}", ids(&r));
    let f = r.findings.iter().find(|f| f.id == "missing-dep").unwrap();
    assert!(f.detail.contains("Fabric API"));
    assert_eq!((f.actions[0].kind.as_str(), f.actions[1].kind.as_str()), ("addDeps", "search"));
}

#[test]
fn crash_missing_dep_alt_wording() {
    let log = "\t - Mod 'Foo' (foo) 1.0 requires version 0.90.0 or later of fabric-api, which is missing!";
    let r = analyze_text(log, "", Some(1), &env());
    assert!(ids(&r).contains(&"missing-dep".to_string()), "{:?}", r.findings);
}

#[test]
fn crash_out_of_memory_suggests_more_ram() {
    let r = analyze_text("Exception in thread \"main\" java.lang.OutOfMemoryError: Java heap space", "", Some(1), &env());
    let f = r.findings.iter().find(|f| f.id == "oom").expect("oom");
    let a = &f.actions[0];
    assert_eq!(a.kind, "ram");
    assert!(a.arg["mb"].as_u64().unwrap() > 2048);
}

#[test]
fn crash_java_version_and_corrupt_and_args() {
    let r = analyze_text("java.lang.UnsupportedClassVersionError: x has been compiled by a more recent version of the Java Runtime (class file version 65.0), this version only recognizes up to 61.0", "", Some(1), &env());
    let f = r.findings.iter().find(|f| f.id == "java-version").unwrap();
    assert!(f.detail.contains("Java 21"), "{}", f.detail);
    assert!(ids(&analyze_text("java.util.zip.ZipException: zip END header not found", "", Some(1), &env())).contains(&"corrupt".to_string()));
    assert!(ids(&analyze_text("Unrecognized VM option 'UseFoo'", "", Some(1), &env())).contains(&"jvm-args".to_string()));
    let mut e = env();
    e.custom_java_args = false;
    assert!(!ids(&analyze_text("Unrecognized VM option 'UseFoo'", "", Some(1), &e)).contains(&"jvm-args".to_string()));
}

#[test]
fn crash_report_suspects_get_disable_action() {
    let report = "---- Minecraft Crash Report ----\nSuspected Mods: Bad Mod (badmod)\nDetails:\n";
    let r = analyze_text("", report, Some(-1), &env());
    assert_eq!(r.suspects, vec!["Bad Mod (badmod)"]);
    let f = r.findings.iter().find(|f| f.id == "suspects").unwrap();
    assert_eq!(f.actions[0].kind, "disable");
    assert_eq!(f.actions[0].arg["fileName"], "badmod-1.0.jar");
    // no suspects
    let r = analyze_text("", "Suspected Mods: NONE\n", Some(-1), &env());
    assert!(r.suspects.is_empty());
}

#[test]
fn crash_unknown_fallback_and_clean_exit() {
    assert_eq!(ids(&analyze_text("nothing interesting", "", Some(1), &env())), vec!["unknown"]);
    assert!(analyze_text("nothing interesting", "", Some(0), &env()).findings.is_empty());
}

#[test]
fn ram_recommendation() {
    assert_eq!(recommend_ram(0, 16384), 2048);
    assert_eq!(recommend_ram(60, 16384), 4096);
    assert_eq!(recommend_ram(200, 16384), 6144);
    assert_eq!(recommend_ram(400, 16384), 8192);
    assert_eq!(recommend_ram(400, 8192), 5120, "no more than ~65% of the computer's memory");
    assert_eq!(recommend_ram(400, 4096), 2560 + 0, "small computer: {}", recommend_ram(400, 4096));
}

#[test]
fn server_addresses_and_join_args() {
    assert_eq!(servers::parse_addr("mc.example.pl"), Some(("mc.example.pl".into(), 25565)));
    assert_eq!(servers::parse_addr(" mc.example.pl:25570 "), Some(("mc.example.pl".into(), 25570)));
    assert_eq!(servers::parse_addr("a b"), None);
    assert_eq!(servers::parse_addr("host:99999"), None);
    assert_eq!(servers::parse_addr(""), None);
    assert_eq!(servers::join_args("1.20.4", "h", 1), vec!["--quickPlayMultiplayer", "h:1"]);
    assert_eq!(servers::join_args("1.19.2", "h", 2), vec!["--server", "h", "--port", "2"]);
    assert_eq!(servers::join_args("1.8.9", "h", 2), vec!["--server", "h", "--port", "2"]);
    assert_eq!(servers::join_args("24w14a", "h", 3)[0], "--quickPlayMultiplayer");
}

#[tokio::test]
async fn server_ping_against_fake_server() {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut buf = [0u8; 256];
        let _ = s.read(&mut buf).await; // handshake + status request
        let json = br#"{"version":{"name":"1.20.1","protocol":763},"players":{"max":20,"online":3},"description":{"text":"\u00a7aWelcome ","extra":[{"text":"player"}]}}"#;
        let mut payload = vec![0u8];
        let mut len = json.len() as u32;
        loop {
            let b = (len & 0x7f) as u8;
            len >>= 7;
            if len == 0 {
                payload.push(b);
                break;
            }
            payload.push(b | 0x80);
        }
        payload.extend(json);
        let mut pkt = vec![];
        let mut l2 = payload.len() as u32;
        loop {
            let b = (l2 & 0x7f) as u8;
            l2 >>= 7;
            if l2 == 0 {
                pkt.push(b);
                break;
            }
            pkt.push(b | 0x80);
        }
        pkt.extend(payload);
        s.write_all(&pkt).await.unwrap();
    });
    let st = servers::ping(&format!("127.0.0.1:{port}")).await;
    assert!(st.online, "{:?}", st.error);
    assert_eq!((st.players, st.max, st.version.as_str(), st.motd.as_str()), (3, 20, "1.20.1", "Welcome player"));
    let off = servers::ping("127.0.0.1:1").await;
    assert!(!off.online && off.error.is_some());
}

#[test]
fn crash_new_rules() {
    let r = analyze_text("java.lang.NoSuchMethodError: 'void net.minecraft.Foo.bar()'", "", Some(1), &env());
    assert!(ids(&r).contains(&"incompatible".to_string()), "{:?}", ids(&r));
    let r = analyze_text("[main/ERROR]: Mixin apply failed badmod.mixins.json:FooMixin from mod badmod -> net.minecraft.Bar", "", Some(1), &env());
    let f = r.findings.iter().find(|f| f.id == "mixin").expect("mixin");
    assert_eq!(f.actions[0].arg["fileName"], "badmod-1.0.jar");
    assert!(ids(&analyze_text("Error: Could not find or load main class net.minecraft.client.main.Main", "", Some(1), &env())).contains(&"main-class".to_string()));
    // Forge – missing dependencies
    let forge = "Missing or unsupported mandatory dependencies:\n\tMod ID: 'geckolib', Requested by: 'someMod', Expected range: '[4.0,)', Actual version: '[MISSING]'";
    let r = analyze_text(forge, "", Some(1), &env());
    assert!(r.findings.iter().any(|f| f.id == "missing-dep" && f.detail.contains("geckolib")), "{:?}", ids(&r));
    // a plain OOM is not an incompatibility error
    assert!(!ids(&analyze_text("OutOfMemoryError: NoClassDefFoundError", "", Some(1), &env())).contains(&"incompatible".to_string()));
}

fn nbt_string(s: &str) -> Vec<u8> {
    let mut v = (s.len() as u16).to_be_bytes().to_vec();
    v.extend(s.as_bytes());
    v
}

#[test]
fn servers_dat_parser_reads_names_and_addresses() {
    let mut d = vec![10u8];
    d.extend(nbt_string(""));
    d.extend([9u8]);
    d.extend(nbt_string("servers"));
    d.push(10);
    d.extend(2i32.to_be_bytes());
    for (name, ip, extra) in [("My server", "mc.example.pl", true), ("Second", "play.test:25570", false)] {
        if extra {
            d.push(1); // byte (e.g. hidden) – must be skipped
            d.extend(nbt_string("hidden"));
            d.push(0);
        }
        d.push(8);
        d.extend(nbt_string("ip"));
        d.extend(nbt_string(ip));
        d.push(8);
        d.extend(nbt_string("name"));
        d.extend(nbt_string(name));
        d.push(0);
    }
    d.push(0);
    let v = servers::parse_servers_dat(&d);
    assert_eq!(v, vec![("My server".to_string(), "mc.example.pl".to_string()), ("Second".to_string(), "play.test:25570".to_string())]);
    // garbage and truncated data do not cause a panic
    assert!(servers::parse_servers_dat(&d[..20]).len() <= 2);
    assert!(servers::parse_servers_dat(b"\x1f\x8b garbage").is_empty());
}

#[test]
fn env_parsing_and_downscale() {
    let (ok, bad) = glass_launcher::launch::parse_env("FOO=bar\n# comment\n\nMESA_GL_VERSION_OVERRIDE = 4.5\n9BAD=1\nno_equals_sign\nA B=1");
    assert_eq!(ok, vec![("FOO".into(), "bar".into()), ("MESA_GL_VERSION_OVERRIDE".into(), "4.5".into())]);
    assert_eq!(bad.len(), 3);
    let src = vec![100u8; 8 * 4 * 3];
    let (out, w, h) = glass_launcher::screens::downscale(&src, 8, 4, 3, 4);
    assert_eq!((w, h, out.len()), (4, 2, 4 * 2 * 3));
    assert!(out.iter().all(|b| *b == 100));
}

#[test]
fn json_backup_recovers_from_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("cfg.json");
    glass_launcher::store::write_json_atomic(&p, &serde_json::json!({"v": 1})).unwrap();
    glass_launcher::store::write_json_atomic(&p, &serde_json::json!({"v": 2})).unwrap();
    std::fs::write(&p, b"{ corrupted").unwrap();
    let v: serde_json::Value = glass_launcher::store::read_json(&p).expect("recovered from .bak");
    assert_eq!(v["v"], 1);
}

#[test]
fn log4j_xml_from_the_game_is_folded_into_readable_lines() {
    use glass_launcher::launch::Log4jFolder;
    use glass_launcher::logger::Level;
    let mut f = Log4jFolder::default();
    let raw = [
        r#"  <log4j:Event logger="net.neoforged.fml.loading.ImmediateWindowHandler" timestamp="1797528077924" level="INFO" thread="main">"#,
        r#"    <log4j:Message><![CDATA[Loading ImmediateWindowProvider fmlearlywindow]]></log4j:Message>"#,
        r#"  </log4j:Event>"#,
    ];
    let mut out = vec![];
    for l in raw {
        out.extend(f.feed(l));
    }
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].1, "[main] ImmediateWindowHandler: Loading ImmediateWindowProvider fmlearlywindow");
    assert!(matches!(out[0].0, Level::Info));
    // warnings keep their level, multi-line messages and plain lines pass through
    let mut out = vec![];
    for l in [r#"<log4j:Event logger="a.b.Mixin" timestamp="1" level="WARN" thread="Render thread">"#, "<log4j:Message><![CDATA[first", "second]]></log4j:Message>", "</log4j:Event>", "plain stderr line"] {
        out.extend(f.feed(l));
    }
    assert_eq!(out.len(), 3);
    assert!(matches!(out[0].0, Level::Warn) && out[0].1.starts_with("WARN [Render thread] Mixin: first"));
    assert_eq!(out[1].1, "    second");
    assert_eq!(out[2].1, "plain stderr line");
}
