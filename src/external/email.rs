use crate::config::EmailConfig;
use crate::error::{AppError, AppResult};
use serde_json::json;

#[derive(Clone)]
pub struct EmailService {
    config: EmailConfig,
    client: reqwest::Client,
}

impl EmailService {
    pub fn new(config: EmailConfig) -> Self {
        Self {
            config,
            client: reqwest::Client::new(),
        }
    }

    pub async fn send_contact_email(
        &self,
        email: &str,
        firstname: &str,
        lastname: &str,
        phone: &str,
        content: &str,
    ) -> AppResult<()> {
        let name = format!("{firstname} {lastname}");
        let name = name.trim();
        let subject = format!("Contact Form Submission from {name}");
        let body = format!(
            "You have received a new contact form submission.\n\n\
             Name: {name}\n\
             Email: {email}\n\
             Phone: {phone}\n\n\
             Message:\n{content}"
        );

        // Let staff reply straight to the customer. Skip addresses Resend would reject,
        // so the inquiry itself is still delivered.
        let customer = email.trim();
        let reply_to = is_plain_email(customer).then_some(customer);

        self.send_email(
            &self.config.from_email,
            &self.config.to_email,
            reply_to,
            &subject,
            &body,
        )
        .await?;

        log::info!("Contact email sent from {email}");
        Ok(())
    }

    pub async fn send_subscribe_email(&self, email: &str) -> AppResult<()> {
        let subject = "New Newsletter Subscription";
        let body = format!("A new user has subscribed to the newsletter.\n\nEmail: {email}");

        self.send_email(
            &self.config.from_email,
            &self.config.to_email,
            None,
            subject,
            &body,
        )
        .await?;

        log::info!("Subscribe email sent for {email}");
        Ok(())
    }

    async fn send_email(
        &self,
        from: &str,
        to: &str,
        reply_to: Option<&str>,
        subject: &str,
        body: &str,
    ) -> AppResult<()> {
        if self.config.resend_api_key.is_empty() {
            return Err(AppError::InternalError(
                "RESEND_API_KEY not configured".to_string(),
            ));
        }

        let mut payload = json!({
            "from": from,
            "to": [to],
            "subject": subject,
            "text": body,
        });
        if let Some(reply_to) = reply_to {
            payload["reply_to"] = json!(reply_to);
        }

        let res = self
            .client
            .post("https://api.resend.com/emails")
            .header("Authorization", format!("Bearer {}", self.config.resend_api_key))
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| AppError::ExternalApiError(format!("Resend request error: {e}")))?;

        if !res.status().is_success() {
            let status = res.status();
            let text = res
                .text()
                .await
                .unwrap_or_else(|_| "unknown error".to_string());
            return Err(AppError::ExternalApiError(format!(
                "Resend API error {status}: {text}"
            )));
        }

        Ok(())
    }
}

/// A single bare address such as `name@example.com`.
fn is_plain_email(value: &str) -> bool {
    let allowed = |c: char| c.is_ascii_graphic() && !"<>()[],;:\\\"".contains(c);
    match value.split_once('@') {
        Some((user, domain)) => {
            !user.is_empty()
                && value.chars().all(allowed)
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !domain.contains("..")
        }
        None => false,
    }
}
