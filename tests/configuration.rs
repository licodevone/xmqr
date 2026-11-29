use std::process::Stdio;
#[cfg(unix)]
use std::{
    thread,
    time::{Duration, Instant},
};
// P52: configuration is validated before state is created, using child envs.
use std::{fs, process::Command};

fn broker(path: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mqtt-broker"));
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("MQTT_") {
            command.env_remove(key);
        }
    }
    command.env("MQTT_CONFIG", path);
    command
}

#[test]
fn rejects_publication_limit_with_invalid_entry_or_anonymous_mode() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let base = "version=1\n[broker]\nmode='open-lab'\nbind='127.0.0.1:1883'\nstate_dir='state'\n";
    for (entry, reason) in [
        (
            "username='device'\nmessages_per_second=0\nburst=1",
            "invalid username or publication rate",
        ),
        (
            "username='device'\nmessages_per_second=1\nburst=1",
            "publication limits require authenticated clients",
        ),
    ] {
        fs::write(&path, format!("{base}[[publish_limits]]\n{entry}\n")).unwrap();
        let output = broker(&path).arg("--check-config").output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains(reason));
        assert!(!directory.path().join("state").exists());
    }
    fs::write(directory.path().join("users.toml"), "users=[]\n").unwrap();
    let authenticated = base.replace("open-lab", "password-lab");
    let rule = "[[publish_limits]]\nusername='device'\nmessages_per_second=1\nburst=1\n";
    fs::write(
        &path,
        format!("{authenticated}[security]\nusers_file='users.toml'\n{rule}"),
    )
    .unwrap();
    assert!(
        broker(&path)
            .arg("--check-config")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!directory.path().join("state").exists());
}

#[cfg_attr(not(unix), ignore = "requires Unix TCP integration environment")]
#[tokio::test]
async fn publication_rate_wire_rejects_excess_without_confirming_it() {
    use argon2::password_hash::{PasswordHasher, SaltString};
    use std::{io::ErrorKind, net::TcpListener, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{sleep, timeout},
    };

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reservation.local_addr().unwrap();
    let salt = SaltString::encode_b64(b"p277-fixture-salt").unwrap();
    let hash = mqtt_broker::auth::argon2_context()
        .hash_password(b"fixture-pass", &salt)
        .unwrap();
    fs::write(
        directory.path().join("users.toml"),
        format!("[[users]]\nusername='device'\npassword_hash='{hash}'\n"),
    )
    .unwrap();
    fs::write(&path, format!("version=1\n[broker]\nmode='password-lab'\nbind='{address}'\nstate_dir='state'\n[security]\nusers_file='users.toml'\n[[publish_limits]]\nusername='device'\nmessages_per_second=1\nburst=1\n")).unwrap();
    drop(reservation);
    let _child = BrokerChild(broker(&path).stdout(Stdio::null()).spawn().unwrap());

    timeout(Duration::from_secs(15), async {
        let mut stream = loop {
            match TcpStream::connect(address).await {
                Ok(stream) => break stream,
                Err(error) if error.kind() == ErrorKind::ConnectionRefused => sleep(Duration::from_millis(20)).await,
                Err(error) => panic!("fixture could not connect: {error}"),
            }
        };
        let body = b"\x00\x04MQTT\x05\xc2\x00\x1e\x00\x00\x04rate\x00\x06device\x00\x0cfixture-pass";
        let mut connect = vec![0x10, u8::try_from(body.len()).unwrap()];
        connect.extend_from_slice(body);
        stream.write_all(&connect).await.unwrap();
        let mut header = [0; 2];
        stream.read_exact(&mut header).await.unwrap();
        assert_eq!(header[0], 0x20);
        let mut connack = vec![0; usize::from(header[1])];
        stream.read_exact(&mut connack).await.unwrap();
        assert_eq!(connack[1], 0);
        // Coalesce three publications so no reconnect or deliberate delay can refill the bucket.
        stream.write_all(b"\x32\x07\x00\x01t\x00\x01\x00a\x32\x07\x00\x01t\x00\x02\x00b\x30\x05\x00\x01t\x00c").await.unwrap();
        let mut reply = [0; 14];
        stream.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply, [0x40, 2, 0, 1, 0x40, 4, 0, 2, 0x97, 0, 0xe0, 2, 0x96, 0]);
    }).await.unwrap();
}

#[test]
fn check_config_refuses_invalid_or_unmatched_listener_protocols() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let base = "version=1\n[broker]\nmode='open-lab'\nbind='127.0.0.1:1883'\nstate_dir='state'\n";
    let policy = "[[listener_protocols]]\nbind='127.0.0.1:1883'\n";
    for versions in ["[]", "[3]", "[5, 5]", "[4, 5, 4]"] {
        fs::write(
            &path,
            format!("{base}{policy}accept_protocol_versions={versions}\n"),
        )
        .unwrap();
        assert_eq!(
            broker(&path)
                .arg("--check-config")
                .output()
                .unwrap()
                .status
                .code(),
            Some(2)
        );
    }
    let valid = format!("{policy}accept_protocol_versions=[5]\n");
    fs::write(&path, format!("{base}{valid}{valid}")).unwrap();
    assert_eq!(
        broker(&path)
            .arg("--check-config")
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    fs::write(&path, format!("{base}{valid}")).unwrap();
    let invalid = broker(&path)
        .arg("--check-config")
        .env("MQTT_BIND", "127.0.0.1:1884")
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("unknown MQTT bind"));
    assert!(
        broker(&path)
            .arg("--check-config")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!directory.path().join("state").exists());
}

struct BrokerChild(std::process::Child);

impl Drop for BrokerChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg_attr(not(unix), ignore = "requires Unix TCP integration environment")]
#[tokio::test]
async fn tcp_admits_2000_mqtt_clients_rejects_excess_and_reuses_slot() {
    use std::{
        io::{self, ErrorKind},
        net::TcpListener,
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{sleep, timeout},
    };

    async fn handshake(stream: &mut TcpStream, index: u16) -> io::Result<[u8; 4]> {
        let client_id = format!("p274-{index:04}");
        let mut connect = b"\x10\x15\x00\x04MQTT\x04\x02\x00\x00\x00\x09".to_vec();
        connect.extend_from_slice(client_id.as_bytes());
        stream.write_all(&connect).await?;
        let mut reply = [0; 4];
        stream.read_exact(&mut reply).await?;
        Ok(reply)
    }

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reservation.local_addr().unwrap();
    fs::write(
        &path,
        format!(
            "version=1\n[broker]\nmode='open-lab'\nbind='{address}'\nstate_dir='state'\n\
             [limits]\nmax_connections=2000\nmax_sessions=2000"
        ),
    )
    .unwrap();
    drop(reservation);
    let mut command = broker(&path);
    command.env("RUST_LOG", "warn").stdout(Stdio::null());
    let _child = BrokerChild(command.spawn().unwrap());
    let first = timeout(Duration::from_secs(5), async {
        loop {
            match TcpStream::connect(address).await {
                Ok(stream) => break Ok(stream),
                Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
                    sleep(Duration::from_millis(20)).await;
                }
                Err(error) => break Err(error),
            }
        }
    })
    .await
    .expect("fixture broker did not bind before the deadline")
    .expect("could not connect to the fixture broker");

    timeout(Duration::from_secs(180), async {
        let mut clients = Vec::with_capacity(2000);
        clients.push(first);
        for index in 0..2000_u16 {
            if index != 0 {
                clients.push(TcpStream::connect(address).await.unwrap());
            }
            let client = clients.last_mut().unwrap();
            assert_eq!(handshake(client, index).await.unwrap(), [0x20, 2, 0, 0]);
        }
        let mut excess = TcpStream::connect(address).await.unwrap();
        match excess.read(&mut [0]).await {
            Ok(0) => {}
            Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
            other => panic!("connection at full quota was not closed: {other:?}"),
        }
        for client in &mut clients {
            client.write_all(&[0xc0, 0]).await.unwrap();
            let mut pong = [0; 2];
            client.read_exact(&mut pong).await.unwrap();
            assert_eq!(pong, [0xd0, 0]);
        }
        let mut released = clients.pop().unwrap();
        released.write_all(&[0xe0, 0]).await.unwrap();
        assert_eq!(released.read(&mut [0]).await.unwrap(), 0);
        // Socket closure can become observable just before the task drops its permit.
        loop {
            let mut replacement = TcpStream::connect(address).await.unwrap();
            match handshake(&mut replacement, 2001).await {
                Ok(reply) => {
                    assert_eq!(reply, [0x20, 2, 0, 0]);
                    break;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::UnexpectedEof
                            | ErrorKind::ConnectionReset
                            | ErrorKind::BrokenPipe
                    ) =>
                {
                    sleep(Duration::from_millis(20)).await;
                }
                Err(error) => panic!("replacement connection failed: {error}"),
            }
        }
    })
    .await
    .expect("capacity scenario did not finish");
}

async fn ws_exchange(
    address: std::net::SocketAddr,
    connect: &[u8],
) -> Option<async_tungstenite::tungstenite::Message> {
    use async_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    use futures_util::StreamExt as _;
    let mut request = format!("ws://{address}/mqtt")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("Sec-WebSocket-Protocol", "mqtt".parse().unwrap());
    tokio::time::timeout(std::time::Duration::from_secs(4), async {
        let (mut ws, _) = async_tungstenite::tokio::connect_async(request)
            .await
            .unwrap();
        ws.send(Message::Binary(connect.to_vec().into()))
            .await
            .unwrap();
        ws.next().await.transpose().unwrap()
    })
    .await
    .unwrap()
}

#[cfg_attr(not(unix), ignore = "requires Unix TCP integration environment")]
#[tokio::test]
async fn saturated_tcp_listener_preserves_websocket_admission() {
    use async_tungstenite::tungstenite::Message;
    use std::{io::ErrorKind, net::TcpListener, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{sleep, timeout},
    };

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let tcp_reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let ws_reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = tcp_reservation.local_addr().unwrap();
    let ws = ws_reservation.local_addr().unwrap();
    fs::write(
        &path,
        format!(
            "version=1\n[broker]\nmode='open-lab'\nbind='{tcp}'\nws_bind='{ws}'\nstate_dir='state'\n\
             [limits]\nmax_connections=2\n[[listener_limits]]\nbind='{tcp}'\nmax_connections=1\n\
             [[listener_limits]]\nbind='{ws}'\nmax_connections=1"
        ),
    )
    .unwrap();
    drop(tcp_reservation);
    drop(ws_reservation);
    let _child = BrokerChild(broker(&path).stdout(Stdio::null()).spawn().unwrap());
    let deadline = Duration::from_secs(5);
    let mut first = timeout(deadline, async {
        loop {
            match TcpStream::connect(tcp).await {
                Ok(stream) => break Ok(stream),
                Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
                    sleep(Duration::from_millis(20)).await;
                }
                Err(error) => break Err(error),
            }
        }
    })
    .await
    .unwrap()
    .unwrap();
    first
        .write_all(b"\x10\x11\x00\x04MQTT\x04\x02\x00\x1e\x00\x05test1")
        .await
        .unwrap();
    let mut connack = [0; 4];
    timeout(deadline, first.read_exact(&mut connack))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(connack, [0x20, 2, 0, 0]);
    let mut excess = TcpStream::connect(tcp).await.unwrap();
    match timeout(deadline, excess.read(&mut [0])).await.unwrap() {
        Ok(0) => {}
        Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
        result => panic!("excess TCP was not rejected: {result:?}"),
    }
    assert_eq!(
        ws_exchange(ws, b"\x10\x11\x00\x04MQTT\x04\x02\x00\x1e\x00\x05test2").await,
        Some(Message::Binary(vec![0x20, 2, 0, 0].into()))
    );
    first.write_all(&[0xc0, 0]).await.unwrap();
    let mut pong = [0; 2];
    timeout(deadline, first.read_exact(&mut pong))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pong, [0xd0, 0]);
}

#[cfg(unix)]
#[tokio::test]
async fn tcp_and_websocket_listeners_enforce_independent_mqtt_versions() {
    use async_tungstenite::tungstenite::Message;
    use std::{net::TcpListener, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{sleep, timeout},
    };
    const V311: &[u8] = b"\x10\x11\x00\x04MQTT\x04\x02\x00\x1e\x00\x05test1";
    const V5: &[u8] = b"\x10\x12\x00\x04MQTT\x05\x02\x00\x1e\x00\x00\x05test1";
    const V5_MAX_4: &[u8] =
        b"\x10\x17\x00\x04MQTT\x05\x02\x00\x1e\x05\x27\x00\x00\x00\x04\x00\x05test1";
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let tcp_reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let ws_reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp = tcp_reservation.local_addr().unwrap();
    let ws = ws_reservation.local_addr().unwrap();
    fs::write(
        &path,
        format!("version=1\n[broker]\nmode='open-lab'\nbind='{tcp}'\nws_bind='{ws}'\nstate_dir='state'\n\
            [[listener_protocols]]\nbind='{tcp}'\naccept_protocol_versions=[5]\n\
            [[listener_protocols]]\nbind='{ws}'\naccept_protocol_versions=[4]\n"),
    ).unwrap();
    drop(tcp_reservation);
    drop(ws_reservation);
    let _child = BrokerChild(broker(&path).stdout(Stdio::null()).spawn().unwrap());
    let deadline = Duration::from_secs(5);
    let mut denied = timeout(deadline, async {
        loop {
            if let Ok(stream) = TcpStream::connect(tcp).await {
                break stream;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("could not connect to the fixture broker");
    denied.write_all(V311).await.unwrap();
    let mut response = Vec::new();
    timeout(deadline, denied.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(response, [0x20, 2, 0, 0x01]);
    let mut active = TcpStream::connect(tcp).await.unwrap();
    active.write_all(V5).await.unwrap();
    let mut header = [0; 2];
    timeout(deadline, active.read_exact(&mut header))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(header[0], 0x20);
    assert!(header[1] >= 3 && header[1] < 128);
    let mut body = vec![0; usize::from(header[1])];
    timeout(deadline, active.read_exact(&mut body))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&body[..2], &[0, 0]);
    assert_eq!(
        ws_exchange(ws, V5).await,
        Some(Message::Binary(vec![0x20, 3, 0, 0x84, 0].into()))
    );
    assert!(matches!(
        ws_exchange(ws, V5_MAX_4).await,
        None | Some(Message::Close(_))
    ));
    active.write_all(&[0xc0, 0]).await.unwrap();
    let mut pong = [0; 2];
    timeout(deadline, active.read_exact(&mut pong))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        pong,
        [0xd0, 0],
        "a refused CONNECT must not take over a session"
    );
    active.write_all(&[0xe0, 0]).await.unwrap();
    assert_eq!(
        ws_exchange(ws, V311).await,
        Some(Message::Binary(vec![0x20, 2, 0, 0].into()))
    );
}

#[test]
fn check_config_reports_effective_limits_without_touching_state() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    fs::write(
        &path,
        "version=1\n[broker]\nmode='open-lab'\nstate_dir='private-fixture'\n[limits]\nmax_connections=1",
    )
    .unwrap();
    let output = broker(&path)
        .arg("--check-config")
        .env("MQTT_MAX_CONNECTIONS", "3")
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], true);
    assert_eq!(report["profile"], "open-lab");
    assert_eq!(report["max_connections"], 3);
    assert!(!directory.path().join("private-fixture").exists());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("private-fixture"));
}

#[test]
fn check_config_validates_listener_quota_against_effective_bind_and_global_limit() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let base = "version=1\n[broker]\nmode='open-lab'\nbind='127.0.0.1:1883'\nstate_dir='state'\n[limits]\nmax_connections=2\n";
    let valid = "[[listener_limits]]\nbind='127.0.0.1:1883'\nmax_connections=2\n";
    for bad in [
        valid.replace("1883", "1884"),
        valid.replace("1883", "0"),
        valid.replace("=2", "=0"),
        valid.replace("=2", "=3"),
        format!("{valid}{valid}"),
    ] {
        fs::write(&path, format!("{base}{bad}")).unwrap();
        let output = broker(&path).arg("--check-config").output().unwrap();
        assert_eq!(output.status.code(), Some(2));
    }
    fs::write(&path, format!("{base}{valid}")).unwrap();
    let run = |key, value| {
        broker(&path)
            .arg("--check-config")
            .env(key, value)
            .output()
            .unwrap()
    };
    assert!(run("MQTT_MAX_CONNECTIONS", "2").status.success());
    assert_eq!(run("MQTT_MAX_CONNECTIONS", "1").status.code(), Some(2));
    assert_eq!(run("MQTT_BIND", "127.0.0.1:1884").status.code(), Some(2));
    assert!(!directory.path().join("state").exists());
}

#[test]
fn check_config_accepts_500_1000_and_2000_connections_and_sessions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    for limit in [500, 1000, 2000] {
        fs::write(
            &path,
            format!(
                "version=1\n[broker]\nmode='open-lab'\nstate_dir='state'\n\
                 [limits]\nmax_connections={limit}\nmax_sessions={limit}"
            ),
        )
        .unwrap();
        let output = broker(&path).arg("--check-config").output().unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["max_connections"], limit);
        assert!(!directory.path().join("state").exists());
    }
}

#[test]
fn check_config_rejects_invalid_overrides_and_missing_security_files() {
    for (configuration, overrides) in [
        (
            "[broker]\nmode='open-lab'\nstate_dir='state'",
            Some(("MQTT_MAX_CONNECTIONS", "private-fixture")),
        ),
        (
            "[broker]\nmode='open-lab'\nstate_dir='state'\nwss_allowed_origins=['https://private-fixture.example']",
            None,
        ),
        (
            "[broker]\nmode='secure-mtls'\nstate_dir='state'\n[tls]\nserver_cert='private-fixture'\nserver_key='missing.key'\nclient_ca='missing.ca'\n[security]\nbundle='missing.toml'",
            None,
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("broker.toml");
        fs::write(&path, format!("version=1\n{configuration}")).unwrap();
        let mut command = broker(&path);
        if let Some((key, value)) = overrides {
            command.env(key, value);
        }
        let output = command.arg("--check-config").output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, [0_u8; 0]);
        assert!(!String::from_utf8_lossy(&output.stderr).contains("private-fixture"));
        assert!(!directory.path().join("state").exists());
    }
}

#[test]
fn check_config_rejects_oversized_tls_material_without_disclosing_paths() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let material = directory.path().join("private-pem-fixture");
    fs::File::create(material)
        .unwrap()
        .set_len(1024 * 1024 + 1)
        .unwrap();
    fs::write(
        &path,
        "version=1\n[broker]\nmode='tls-password'\nstate_dir='state'\n[tls]\nserver_cert='private-pem-fixture'\nserver_key='key.pem'\n[security]\nbundle='bundle.toml'",
    )
    .unwrap();
    let output = broker(&path).arg("--check-config").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, [] as [u8; 0]);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("materiais TLS"));
    assert!(!error.contains("private-pem-fixture"));
    assert!(!directory.path().join("state").exists());
}

#[test]
fn invalid_configuration_never_creates_state_or_echoes_source() {
    for tail in [
        "unknown='private-fixture'",
        "[broker]\nmode='open-lab'\nbind='0.0.0.0:1883'",
        "[broker]\nmode='open-lab'\n[tls]\nserver_key='private-fixture'",
        "[broker]\nmode='open-lab'\n[monitor]\nbind='0.0.0.0:9090'",
        "[broker]\nmode='secure-mtls'",
        "[broker]\nmode='password-lab'\n[security]\nbundle='private-fixture'",
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("broker.toml");
        let state = directory.path().join("state");
        fs::write(&path, format!("version=1\n{tail}\n")).unwrap();
        let output = broker(&path)
            .env("MQTT_STATE_DIR", &state)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!state.exists(), "invalid configuration created state");
        assert!(!String::from_utf8_lossy(&output.stderr).contains("private-fixture"));
    }
}

#[test]
fn invalid_explicit_override_does_not_fall_back_to_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    fs::write(
        &path,
        "version=1\n[broker]\nmode='open-lab'\nbind='127.0.0.1:0'\nstate_dir='state'",
    )
    .unwrap();
    let result = broker(&path).env("MQTT_BIND", "invalid").output().unwrap();
    assert!(!result.status.success());
    assert!(!directory.path().join("state").exists());
}

#[test]
fn invalid_connection_limit_never_creates_state() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let state = directory.path().join("state");
    for value in ["0", "2001", "invalid"] {
        fs::write(
            &path,
            "version=1\n[broker]\nmode='open-lab'\n[limits]\nmax_connections=1",
        )
        .unwrap();
        let output = broker(&path)
            .env("MQTT_STATE_DIR", &state)
            .env("MQTT_MAX_CONNECTIONS", value)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!state.exists());
    }
}

#[cfg(unix)]
#[test]
fn relative_file_configuration_starts_and_stops_durably() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broker.toml");
    let log = directory.path().join("log");
    fs::write(
        &path,
        "version=1\n[broker]\nmode='open-lab'\nbind='127.0.0.1:0'\nstate_dir='state'",
    )
    .unwrap();
    let mut child = broker(&path)
        .env("RUST_LOG", "info")
        .stdout(Stdio::from(fs::File::create(&log).unwrap()))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let ready = loop {
        if fs::read_to_string(&log)
            .unwrap()
            .contains("OPEN LAB listener started")
        {
            break true;
        }
        if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            break false;
        }
        thread::sleep(Duration::from_millis(20));
    };
    if !ready {
        let _ = child.kill();
        let _ = child.wait();
        panic!("TOML listener did not start");
    }
    Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("shutdown deadline");
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(directory.path().join("state/state.snapshot").is_file());
}

#[test]
fn invalid_state_quotas_never_create_state() {
    for (field, key, ceiling) in [
        ("max_sessions", "MQTT_MAX_SESSIONS", 2000),
        ("max_retained", "MQTT_MAX_RETAINED", 256),
        ("max_subscriptions", "MQTT_MAX_SUBSCRIPTIONS", 256),
        ("max_offline", "MQTT_MAX_OFFLINE", 64),
        ("max_inflight", "MQTT_MAX_INFLIGHT", 32),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("broker.toml");
        let state = directory.path().join("state");
        fs::write(
            &path,
            format!("version=1\n[broker]\nmode='open-lab'\n[limits]\n{field}=1"),
        )
        .unwrap();
        for value in ["0".to_owned(), (ceiling + 1).to_string(), "invalid".into()] {
            let output = broker(&path)
                .env("MQTT_STATE_DIR", &state)
                .env(key, value)
                .output()
                .unwrap();
            assert!(!output.status.success());
            assert!(!state.exists());
        }
    }
}
