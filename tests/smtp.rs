#![cfg(feature = "smtp")]

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use laravel::Application;
use laravel::mail::{self, Attachment, Message};
use saola_kit::SaolaServiceProvider;

mod common;

fn configure_smtp<const N: usize>(env: [(&str, &str); N]) -> Application {
    common::configure()
        .with_envs(env)
        .with_providers(|providers| {
            providers.add(SaolaServiceProvider::new());
        })
        .create()
}

fn read_line(stream: &mut BufReader<TcpStream>) -> io::Result<String> {
    let mut line = String::new();
    stream.read_line(&mut line)?;
    Ok(line)
}

fn receive_mail(listener: TcpListener) -> io::Result<(Vec<String>, Vec<String>)> {
    let (stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut stream = BufReader::new(stream);
    stream.get_mut().write_all(b"220 localhost test relay\r\n")?;

    let mut commands = Vec::new();
    let mut mime = Vec::new();
    loop {
        let line = read_line(&mut stream)?;
        if line.is_empty() {
            break;
        }
        commands.push(line.trim_end().to_owned());
        let reply = match line.split_whitespace().next() {
            Some("EHLO" | "MAIL" | "RCPT") => "250 OK\r\n",
            Some("DATA") => {
                stream.get_mut().write_all(b"354 End with a dot\r\n")?;
                loop {
                    let line = read_line(&mut stream)?;
                    if line == ".\r\n" {
                        break;
                    }
                    if line.is_empty() {
                        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "in DATA"));
                    }
                    mime.push(line);
                }
                "250 Accepted\r\n"
            }
            Some("QUIT") => {
                stream.get_mut().write_all(b"221 OK\r\n")?;
                break;
            }
            _ => "500 Unexpected command\r\n",
        };
        stream.get_mut().write_all(reply.as_bytes())?;
    }

    Ok((commands, mime))
}

#[tokio::test]
async fn delivers_mime_via_the_configured_smtp_mailer() -> laravel::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port().to_string();
    let relay = thread::spawn(move || receive_mail(listener));
    let app = configure_smtp([
        ("MAIL_MAILER", "smtp"),
        ("MAIL_HOST", "127.0.0.1"),
        ("MAIL_PORT", &port),
        ("MAIL_SCHEME", "none"),
        ("MAIL_FROM_ADDRESS", "sender@example.test"),
    ]);

    app.scope(async || {
        mail::to("reader@example.test")
            .cc("copy@example.test")
            .bcc("blind@example.test")
            .send(
                Message::new()
                    .subject("SMTP test")
                    .text("Text body")
                    .html("<p>HTML body</p>")
                    .attach(Attachment::from_bytes(b"attachment".as_slice(), "note.txt")),
            )
            .await
    })
    .await?;

    let (commands, mime) = relay.join().unwrap()?;
    for address in ["reader", "copy", "blind"] {
        assert!(commands.contains(&format!("RCPT TO:<{address}@example.test>")));
    }
    assert!(commands.contains(&"MAIL FROM:<sender@example.test>".to_owned()));
    let mime = mime.concat();
    assert!(mime.contains("Subject: SMTP test"));
    assert!(mime.contains("Text body"));
    assert!(mime.contains("<p>HTML body</p>"));
    assert!(mime.contains("note.txt"));
    assert!(!mime.contains("blind@example.test"));

    Ok(())
}

#[tokio::test]
async fn refuses_plaintext_credentials_before_opening_a_connection() {
    let app = configure_smtp([
        ("MAIL_MAILER", "smtp"),
        ("MAIL_HOST", "127.0.0.1"),
        ("MAIL_SCHEME", "none"),
        ("MAIL_USERNAME", "mail-user"),
        ("MAIL_PASSWORD", "fixture-password"),
    ]);
    let error = app
        .scope(async || {
            mail::to("reader@example.test")
                .send(Message::new().subject("SMTP test").text("Body"))
                .await
        })
        .await
        .unwrap_err();

    assert!(error.to_string().contains("SMTP authentication requires TLS"));
    assert!(!format!("{error:?}").contains("fixture-password"));
}

#[tokio::test]
async fn refuses_to_send_when_starttls_is_unavailable() -> laravel::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port().to_string();
    let relay = thread::spawn(move || receive_mail(listener));
    let app = configure_smtp([
        ("MAIL_MAILER", "smtp"),
        ("MAIL_HOST", "localhost"),
        ("MAIL_PORT", &port),
        ("MAIL_SCHEME", "smtp"),
        ("MAIL_USERNAME", "mail-user"),
        ("MAIL_PASSWORD", "fixture-password"),
    ]);

    let error = app
        .scope(async || {
            mail::to("reader@example.test")
                .send(Message::new().subject("SMTP test").text("Body"))
                .await
        })
        .await
        .unwrap_err();

    let (commands, mime) = relay.join().unwrap()?;
    assert!(commands.iter().any(|command| command.starts_with("EHLO ")));
    assert!(!commands.iter().any(|command| command.starts_with("AUTH ")));
    assert!(!commands.iter().any(|command| command.starts_with("MAIL ")));
    assert!(mime.is_empty());
    assert!(!format!("{error:?}").contains("fixture-password"));
    Ok(())
}

#[tokio::test]
async fn runtime_mailer_follows_the_current_mail_mode_and_replaces_the_sender() -> laravel::Result<()> {
    use saola_kit::smtp::{MailMode, SmtpSettings, SmtpTls, set_mail_mode, use_runtime_mailer};

    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let relay = thread::spawn(move || receive_mail(listener));
    let app = common::configure()
        .with_envs([("MAIL_MAILER", "log")])
        .with_config(|config, env| use_runtime_mailer(config, env))
        .with_providers(|providers| {
            providers.add(SaolaServiceProvider::new());
        })
        .create();

    app.scope(async || {
        // Env + MAIL_MAILER=log: nothing is sent, and sending still succeeds.
        set_mail_mode(MailMode::Env);
        mail::to("reader@example.test").send(Message::new().subject("log only").text("x")).await?;

        set_mail_mode(MailMode::Smtp(SmtpSettings {
            host: "127.0.0.1".into(),
            port: Some(port),
            tls: SmtpTls::None,
            username: None,
            password: None,
            from: Some(("settings@example.test".into(), "Quản trị VN360".into())),
        }));
        mail::to("reader@example.test").send(Message::new().subject("via settings").text("Hello")).await
    })
    .await?;

    let (commands, mime) = relay.join().unwrap()?;
    assert!(commands.contains(&"MAIL FROM:<settings@example.test>".to_owned()));
    let mime = mime.concat();
    assert!(mime.contains("settings@example.test"));
    assert!(!mime.contains("hello@example.com"), "configured sender replaced");
    assert!(mime.contains("Subject: via settings"));
    set_mail_mode(MailMode::Env);
    Ok(())
}
