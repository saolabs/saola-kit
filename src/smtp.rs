use std::net::IpAddr;

use laravel::config::mail::MailerConfig;
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::mail::{Email, SentMessage, Transport};
use laravel::{Error, Result};
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

const DRIVER: &str = "smtp";

struct SmtpConfig {
    host: String,
    scheme: String,
    port: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

pub(super) fn configure(config: &mut Config, env: &Env) {
    config.set(SmtpConfig {
        host: env.get("MAIL_HOST").unwrap_or_default(),
        scheme: env.get("MAIL_SCHEME").unwrap_or_else(|| "smtp".into()),
        port: env.get("MAIL_PORT"),
        username: env
            .get::<String>("MAIL_USERNAME")
            .filter(|value| !value.is_empty()),
        password: env
            .get::<String>("MAIL_PASSWORD")
            .filter(|value| !value.is_empty()),
    });
    config.mail.add_mailer(DRIVER, MailerConfig::custom(DRIVER));
}

pub(super) fn register(app: &mut Registrar) {
    app.mail().extend(DRIVER, async |app, _| {
        SmtpTransport::new(app.config().section::<SmtpConfig>())
    });
}

type SmtpClient = AsyncSmtpTransport<Tokio1Executor>;

struct SmtpTransport(SmtpClient);

impl SmtpTransport {
    fn new(config: &SmtpConfig) -> Result<Self> {
        let host = config.host.trim();
        if host.is_empty() {
            return Err(Error::msg("SMTP requires MAIL_HOST"));
        }

        let builder = match config.scheme.as_str() {
            "smtp" => SmtpClient::starttls_relay(host),
            "smtps" => SmtpClient::relay(host),
            "none" => {
                if !host.eq_ignore_ascii_case("localhost")
                    && !host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
                {
                    return Err(Error::msg("Unencrypted SMTP requires a loopback MAIL_HOST"));
                }
                if config.username.is_some() || config.password.is_some() {
                    return Err(Error::msg("SMTP authentication requires TLS"));
                }
                Ok(SmtpClient::builder_dangerous(host))
            }
            _ => return Err(Error::msg("MAIL_SCHEME must be smtp, smtps, or none")),
        };
        let mut builder = builder.map_err(|_| Error::msg("Invalid SMTP host for TLS"))?;

        if let Some(port) = &config.port {
            let port = port
                .parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .ok_or_else(|| Error::msg("MAIL_PORT must be between 1 and 65535"))?;
            builder = builder.port(port);
        }

        match (&config.username, &config.password) {
            (Some(username), Some(password)) => {
                builder = builder.credentials(Credentials::new(username.clone(), password.clone()));
            }
            (None, None) => {}
            _ => return Err(Error::msg("Set MAIL_USERNAME and MAIL_PASSWORD together")),
        }

        Ok(Self(builder.build()))
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> Result<SentMessage> {
        let sender = email
            .from()
            .email()
            .parse()
            .map_err(|_| Error::msg("Invalid SMTP sender"))?;
        let recipients = email
            .to()
            .iter()
            .chain(email.cc())
            .chain(email.bcc())
            .map(|address| address.email().parse())
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| Error::msg("Invalid SMTP recipient"))?;
        let envelope = Envelope::new(Some(sender), recipients)
            .map_err(|_| Error::msg("SMTP requires at least one recipient"))?;
        let mime = email.to_mime().await?;

        self.0.send_raw(&envelope, &mime).await.map_err(|error| {
            if let Some(status) = error.status() {
                Error::msg(format!("SMTP server rejected the message or session ({status})"))
            } else {
                Error::msg("SMTP delivery failed while connecting or communicating with the server")
            }
        })?;

        Ok(SentMessage::default())
    }
}
