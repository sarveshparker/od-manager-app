use lettre::message::Message;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::SmtpConfig;

pub struct Mailer {
    from: String,
    transport: Option<AsyncSmtpTransport<Tokio1Executor>>,
}

impl Mailer {
    /// With no SMTP configuration, emails are only logged.
    pub fn new(cfg: Option<&SmtpConfig>) -> Self {
        let Some(cfg) = cfg else {
            return Mailer {
                from: "od-manager@localhost".into(),
                transport: None,
            };
        };
        let builder = match AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&cfg.host) {
            Ok(b) => b.port(cfg.port),
            Err(e) => {
                tracing::warn!("invalid SMTP configuration ({e}); emails will be logged instead");
                return Mailer {
                    from: cfg.from.clone(),
                    transport: None,
                };
            }
        };
        let builder = match (&cfg.username, &cfg.password) {
            (Some(u), Some(p)) => builder.credentials(Credentials::new(u.clone(), p.clone())),
            _ => builder,
        };
        Mailer {
            from: cfg.from.clone(),
            transport: Some(builder.build()),
        }
    }

    /// Never fails the caller: problems are logged.
    pub async fn send(&self, to: &str, subject: &str, body: &str) {
        let Some(transport) = &self.transport else {
            tracing::info!(
                to,
                subject,
                body,
                "email (SMTP not configured, logging only)"
            );
            return;
        };
        let message = Message::builder()
            .from(
                self.from
                    .parse()
                    .unwrap_or_else(|_| "od-manager@localhost".parse().expect("static address")),
            )
            .to(match to.parse() {
                Ok(a) => a,
                Err(e) => {
                    tracing::warn!("cannot send email to {to}: {e}");
                    return;
                }
            })
            .subject(subject)
            .body(body.to_string());
        match message {
            Ok(m) => {
                if let Err(e) = transport.send(m).await {
                    tracing::warn!(to, "failed to send email: {e}");
                }
            }
            Err(e) => tracing::warn!("failed to build email: {e}"),
        }
    }
}
