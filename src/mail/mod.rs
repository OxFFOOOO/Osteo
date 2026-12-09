//! Envoi des factures par e-mail, depuis la messagerie du praticien.
//!
//! - Les réglages (adresse, serveur…) vivent dans le profil du praticien ;
//!   le **mot de passe**, lui, est rangé dans le trousseau du système
//!   (`secrets.rs`), jamais dans la base ni dans les sauvegardes.
//! - L'envoi passe par le trait `Mailer` : la vraie version parle SMTP
//!   (`SmtpMailer`), les tests utilisent `FakeMailer`, sans réseau.
//! - Rien ici ne dépend de l'interface.

pub mod secrets;

use std::fmt;
use std::time::Duration;

use chrono::NaiveDateTime;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use serde::{Deserialize, Serialize};

use crate::model::Invoice;

/// Chiffrement de la connexion au serveur d'envoi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Security {
    /// Connexion chiffrée dès le début (port 465).
    #[default]
    Tls,
    /// Connexion qui passe en chiffré (port 587).
    StartTls,
}

impl Security {
    pub const ALL: [Security; 2] = [Security::Tls, Security::StartTls];

    pub fn label(self) -> &'static str {
        match self {
            Security::Tls => "SSL/TLS (465)",
            Security::StartTls => "STARTTLS (587)",
        }
    }
}

impl fmt::Display for Security {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

pub const DEFAULT_SUBJECT: &str = "Votre {document} n° {numéro}";
pub const DEFAULT_BODY: &str = "Bonjour {prénom},\n\nVeuillez trouver ci-joint votre {document} n° {numéro} du {date}, d'un montant de {montant}.\n\nBien cordialement,\n{praticien}";

/// Les réglages d'envoi d'un praticien (sans le mot de passe).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    /// Vide : messagerie non configurée.
    pub from_address: String,
    pub from_name: String,
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub username: String,
    /// Date du dernier e-mail d'essai réussi.
    pub verified_at: Option<NaiveDateTime>,
    pub subject_template: String,
    pub body_template: String,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            from_address: String::new(),
            from_name: String::new(),
            host: String::new(),
            port: 465,
            security: Security::Tls,
            username: String::new(),
            verified_at: None,
            subject_template: DEFAULT_SUBJECT.into(),
            body_template: DEFAULT_BODY.into(),
        }
    }
}

impl MailSettings {
    pub fn is_configured(&self) -> bool {
        is_valid_address(&self.from_address)
            && !self.host.trim().is_empty()
            && !self.username.trim().is_empty()
    }

    /// La clé du mot de passe dans le trousseau : liée au compte, pas au
    /// praticien (une base d'essai et la vraie base partagent le même compte).
    pub fn secret_key(&self) -> String {
        format!("{}@{}", self.username.trim(), self.host.trim())
    }
}

/// Une messagerie connue : serveur d'envoi et aide éventuelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    pub name: &'static str,
    pub host: &'static str,
    pub port: u16,
    pub security: Security,
    /// Page où créer un « mot de passe d'application », si la messagerie en exige un.
    pub help: Option<&'static str>,
}

const PROVIDERS: &[(&[&str], Provider)] = &[
    (
        &["gmail.com", "googlemail.com"],
        Provider {
            name: "Gmail",
            host: "smtp.gmail.com",
            port: 587,
            security: Security::StartTls,
            help: Some("https://myaccount.google.com/apppasswords"),
        },
    ),
    (
        &[
            "outlook.com",
            "outlook.fr",
            "hotmail.com",
            "hotmail.fr",
            "live.com",
            "live.fr",
            "msn.com",
        ],
        Provider {
            name: "Outlook",
            host: "smtp-mail.outlook.com",
            port: 587,
            security: Security::StartTls,
            help: Some("https://account.microsoft.com/security"),
        },
    ),
    (
        &["orange.fr", "wanadoo.fr"],
        Provider {
            name: "Orange",
            host: "smtp.orange.fr",
            port: 465,
            security: Security::Tls,
            help: None,
        },
    ),
    (
        &["free.fr"],
        Provider {
            name: "Free",
            host: "smtp.free.fr",
            port: 465,
            security: Security::Tls,
            help: None,
        },
    ),
    (
        &["sfr.fr", "neuf.fr"],
        Provider {
            name: "SFR",
            host: "smtp.sfr.fr",
            port: 465,
            security: Security::Tls,
            help: None,
        },
    ),
    (
        &["laposte.net"],
        Provider {
            name: "La Poste",
            host: "smtp.laposte.net",
            port: 465,
            security: Security::Tls,
            help: None,
        },
    ),
    (
        &["yahoo.fr", "yahoo.com"],
        Provider {
            name: "Yahoo",
            host: "smtp.mail.yahoo.com",
            port: 465,
            security: Security::Tls,
            help: Some("https://login.yahoo.com/account/security"),
        },
    ),
    (
        &["icloud.com", "me.com"],
        Provider {
            name: "iCloud",
            host: "smtp.mail.me.com",
            port: 587,
            security: Security::StartTls,
            help: Some("https://appleid.apple.com"),
        },
    ),
];

/// Le serveur d'envoi d'une messagerie courante, d'après le domaine de
/// l'adresse. `None` : domaine inconnu, à régler à la main.
pub fn provider_for(address: &str) -> Option<Provider> {
    let domain = address.trim().rsplit_once('@')?.1.to_lowercase();
    PROVIDERS
        .iter()
        .find(|(domains, _)| domains.contains(&domain.as_str()))
        .map(|(_, p)| *p)
}

/// Une adresse plausible : « x@y.z », sans espace.
pub fn is_valid_address(address: &str) -> bool {
    let address = address.trim();
    match address.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !address.contains(char::is_whitespace)
                && !domain.contains('@')
        }
        None => false,
    }
}

/// « facture » ou « avoir ».
fn document(invoice: &Invoice) -> &'static str {
    if invoice.is_credit_note() {
        "avoir"
    } else {
        "facture"
    }
}

/// Remplit un modèle : {prénom}, {nom}, {numéro}, {date}, {montant},
/// {praticien}, {document}. Un champ inconnu est laissé tel quel.
pub fn fill_template(template: &str, invoice: &Invoice) -> String {
    let s = &invoice.snapshot;
    [
        ("{prénom}", s.patient.first_name.clone()),
        ("{nom}", s.patient.family_name.clone()),
        ("{numéro}", invoice.number()),
        ("{date}", invoice.date.format("%d/%m/%Y").to_string()),
        ("{montant}", invoice.amount.to_string()),
        ("{praticien}", s.issuer.practitioner_name()),
        ("{document}", document(invoice).to_string()),
    ]
    .iter()
    .fold(template.to_string(), |text, (field, value)| {
        text.replace(field, value)
    })
}

/// « Facture 2026-0012.pdf », « Avoir 2026-0013.pdf ».
pub fn attachment_name(invoice: &Invoice) -> String {
    let kind = if invoice.is_credit_note() {
        "Avoir"
    } else {
        "Facture"
    };
    let number: String = invoice
        .number()
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{kind} {number}.pdf")
}

/// Un e-mail prêt à partir.
#[derive(Debug, Clone, PartialEq)]
pub struct OutgoingMail {
    pub to: String,
    pub subject: String,
    pub body: String,
    pub attachment_name: String,
    pub pdf: Vec<u8>,
}

/// Les réglages et le mot de passe, réunis le temps d'un envoi (jamais stockés ensemble).
#[derive(Clone)]
pub struct Account {
    pub settings: MailSettings,
    pub password: String,
}

/// Les erreurs d'envoi, expliquées en français.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    NotConfigured,
    NoPassword,
    InvalidAddress,
    Auth,
    Connection,
    Tls,
    Timeout,
    RecipientRejected,
    Other(String),
}

impl fmt::Display for MailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            MailError::NotConfigured => "Connectez d'abord votre messagerie dans Mon profil.",
            MailError::NoPassword => "Saisissez le mot de passe de votre messagerie.",
            MailError::InvalidAddress => "Adresse e-mail invalide.",
            MailError::Auth => {
                "Identifiant ou mot de passe refusé. Pour Gmail ou Outlook, utilisez un mot de passe d'application."
            }
            MailError::Connection => {
                "Impossible de joindre le serveur d'envoi : vérifiez la connexion Internet et le serveur."
            }
            MailError::Tls => {
                "La connexion chiffrée a échoué : vérifiez le port et le type de sécurité."
            }
            MailError::Timeout => "Le serveur d'envoi ne répond pas (délai dépassé).",
            MailError::RecipientRejected => "Adresse du destinataire refusée par le serveur.",
            MailError::Other(detail) => return write!(f, "Envoi impossible : {detail}"),
        };
        f.write_str(text)
    }
}

impl From<lettre::transport::smtp::Error> for MailError {
    fn from(e: lettre::transport::smtp::Error) -> Self {
        let code = e.status().map(|c| c.to_string()).unwrap_or_default();
        if code.starts_with("535") || code.starts_with("534") || code.starts_with("530") {
            MailError::Auth
        } else if code.starts_with("550") || code.starts_with("553") || code.starts_with("501") {
            MailError::RecipientRejected
        } else if e.is_timeout() {
            MailError::Timeout
        } else if e.is_tls() {
            MailError::Tls
        } else if e.is_permanent() || e.is_transient() {
            MailError::Other(e.to_string())
        } else {
            MailError::Connection
        }
    }
}

/// Construit le message MIME : texte + PDF en pièce jointe.
pub fn build_message(account: &Account, mail: &OutgoingMail) -> Result<Message, MailError> {
    let s = &account.settings;
    let from_name = (!s.from_name.trim().is_empty()).then(|| s.from_name.trim().to_string());
    let from = Mailbox::new(
        from_name,
        s.from_address
            .trim()
            .parse()
            .map_err(|_| MailError::InvalidAddress)?,
    );
    let to: Mailbox = mail
        .to
        .trim()
        .parse()
        .map_err(|_| MailError::InvalidAddress)?;
    let builder = Message::builder()
        .from(from)
        .to(to)
        .subject(mail.subject.clone());
    // Sans PDF (e-mail d'essai) : le texte seul.
    let message = if mail.pdf.is_empty() {
        builder.singlepart(SinglePart::plain(mail.body.clone()))
    } else {
        let pdf = ContentType::parse("application/pdf").expect("type MIME valide");
        builder.multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(mail.body.clone()))
                .singlepart(
                    Attachment::new(mail.attachment_name.clone()).body(mail.pdf.clone(), pdf),
                ),
        )
    };
    message.map_err(|e| MailError::Other(e.to_string()))
}

/// Qui envoie les e-mails (le vrai serveur, ou un faux en test).
pub trait Mailer: Send + Sync {
    fn send(&self, account: &Account, mail: &OutgoingMail) -> Result<(), MailError>;
}

/// L'envoi réel, par SMTP, depuis la messagerie du praticien. (Jamais
/// utilisé par les tests, qui prennent `FakeMailer`.)
#[cfg_attr(test, allow(dead_code))]
pub struct SmtpMailer;

impl Mailer for SmtpMailer {
    fn send(&self, account: &Account, mail: &OutgoingMail) -> Result<(), MailError> {
        let message = build_message(account, mail)?;
        let s = &account.settings;
        let builder = match s.security {
            Security::Tls => SmtpTransport::relay(s.host.trim()),
            Security::StartTls => SmtpTransport::starttls_relay(s.host.trim()),
        }
        .map_err(MailError::from)?;
        let transport = builder
            .port(s.port)
            .credentials(Credentials::new(
                s.username.trim().to_string(),
                account.password.clone(),
            ))
            .timeout(Some(Duration::from_secs(30)))
            .build();
        transport
            .send(&message)
            .map(|_| ())
            .map_err(MailError::from)
    }
}

/// Un faux serveur pour les tests : garde les e-mails, peut échouer sur commande.
#[cfg(test)]
#[derive(Default)]
pub struct FakeMailer {
    pub sent: std::sync::Mutex<Vec<(String, OutgoingMail)>>,
    pub fail: std::sync::Mutex<Option<MailError>>,
}

#[cfg(test)]
impl FakeMailer {
    pub fn fail_with(&self, error: Option<MailError>) {
        *self.fail.lock().unwrap() = error;
    }

    pub fn sent(&self) -> Vec<(String, OutgoingMail)> {
        self.sent.lock().unwrap().clone()
    }
}

#[cfg(test)]
impl Mailer for FakeMailer {
    fn send(&self, account: &Account, mail: &OutgoingMail) -> Result<(), MailError> {
        // Le message doit au moins pouvoir être construit, comme en vrai.
        build_message(account, mail)?;
        if let Some(error) = self.fail.lock().unwrap().clone() {
            return Err(error);
        }
        self.sent
            .lock()
            .unwrap()
            .push((account.password.clone(), mail.clone()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invoicing::tests::{d, invoice};
    use crate::model::invoice::InvoiceKind;

    #[test]
    fn messageries_connues() {
        let gmail = provider_for("Lea.Martin@GMAIL.com").unwrap();
        assert_eq!(
            (gmail.host, gmail.port, gmail.security),
            ("smtp.gmail.com", 587, Security::StartTls)
        );
        assert!(gmail.help.is_some());
        for (address, host) in [
            ("a@hotmail.fr", "smtp-mail.outlook.com"),
            ("a@outlook.com", "smtp-mail.outlook.com"),
            ("a@orange.fr", "smtp.orange.fr"),
            ("a@wanadoo.fr", "smtp.orange.fr"),
            ("a@free.fr", "smtp.free.fr"),
            ("a@laposte.net", "smtp.laposte.net"),
            ("a@yahoo.fr", "smtp.mail.yahoo.com"),
            ("a@icloud.com", "smtp.mail.me.com"),
        ] {
            assert_eq!(
                provider_for(address).map(|p| p.host),
                Some(host),
                "{address}"
            );
        }
        assert_eq!(provider_for("cabinet@mon-osteo.fr"), None);
        assert_eq!(provider_for("pas une adresse"), None);
    }

    #[test]
    fn adresses() {
        for ok in ["a@b.fr", " lea.martin@example.org "] {
            assert!(is_valid_address(ok), "{ok}");
        }
        for bad in [
            "", "a", "a@b", "@b.fr", "a b@c.fr", "a@b.", "a@@b.fr", "a@.fr",
        ] {
            assert!(!is_valid_address(bad), "{bad}");
        }
    }

    #[test]
    fn modeles_et_pieces_jointes() {
        let i = invoice(12, 5500, d(2026, 11, 27));
        assert_eq!(
            fill_template(DEFAULT_SUBJECT, &i),
            "Votre facture n° 2026-0012"
        );
        let body = fill_template(DEFAULT_BODY, &i);
        assert!(body.starts_with("Bonjour Léa,"));
        assert!(body.contains("facture n° 2026-0012 du 27/11/2026, d'un montant de 55,00"));
        assert!(body.ends_with("Camille Dupont"));
        assert_eq!(fill_template("{inconnu} {nom}", &i), "{inconnu} MARTIN");
        assert_eq!(attachment_name(&i), "Facture 2026-0012.pdf");

        let credit = Invoice {
            kind: InvoiceKind::CreditNote,
            ..invoice(13, -5500, d(2026, 11, 28))
        };
        assert_eq!(
            fill_template(DEFAULT_SUBJECT, &credit),
            "Votre avoir n° 2026-0013"
        );
        assert_eq!(attachment_name(&credit), "Avoir 2026-0013.pdf");
        let mut imported = invoice(1, 5500, d(2026, 1, 2));
        imported.snapshot.original_number = Some("F/10234".into());
        assert_eq!(attachment_name(&imported), "Facture F_10234.pdf");
    }

    #[test]
    fn construction_du_message() {
        let account = Account {
            settings: MailSettings {
                from_address: "camille@gmail.com".into(),
                from_name: "Camille Dupont".into(),
                host: "smtp.gmail.com".into(),
                username: "camille@gmail.com".into(),
                ..MailSettings::default()
            },
            password: "secret".into(),
        };
        let mail = OutgoingMail {
            to: "lea@example.fr".into(),
            subject: "Votre facture n° 2026-0012 — éàç".into(),
            body: "Bonjour Léa".into(),
            attachment_name: "Facture 2026-0012.pdf".into(),
            pdf: b"%PDF-1.7 test".to_vec(),
        };
        let raw = String::from_utf8(build_message(&account, &mail).unwrap().formatted()).unwrap();
        assert!(
            raw.contains("From: \"Camille Dupont\" <camille@gmail.com>")
                || raw.contains("From: Camille Dupont <camille@gmail.com>"),
            "{raw}"
        );
        assert!(raw.contains("To: lea@example.fr"));
        assert!(
            raw.contains("Subject: Votre facture") && raw.contains("=?utf-8?b?"),
            "objet accentué encodé :\n{raw}"
        );
        assert!(raw.contains("Content-Type: application/pdf"));
        assert!(raw.contains("filename=\"Facture 2026-0012.pdf\""));
        // Sans PDF (e-mail d'essai) : pas de pièce jointe.
        let plain = OutgoingMail {
            pdf: Vec::new(),
            attachment_name: String::new(),
            ..mail.clone()
        };
        let raw = String::from_utf8(build_message(&account, &plain).unwrap().formatted()).unwrap();
        assert!(!raw.contains("multipart") && !raw.contains("filename"));
        // Destinataire invalide : refusé avant tout envoi.
        let bad = OutgoingMail {
            to: "pas-une-adresse".into(),
            ..mail
        };
        assert_eq!(
            build_message(&account, &bad).unwrap_err(),
            MailError::InvalidAddress
        );
    }

    #[test]
    fn reglages_par_defaut_et_relecture() {
        let s = MailSettings::default();
        assert!(!s.is_configured());
        assert_eq!(s.subject_template, DEFAULT_SUBJECT);
        // Un profil d'une version précédente (sans réglages d'envoi) se relit.
        let p: crate::model::practitioner::Profile = serde_json::from_str("{}").unwrap();
        assert_eq!(p.mail, MailSettings::default());
        let configured = MailSettings {
            from_address: "a@b.fr".into(),
            host: "smtp.b.fr".into(),
            username: "a@b.fr".into(),
            ..s
        };
        assert!(configured.is_configured());
        assert_eq!(configured.secret_key(), "a@b.fr@smtp.b.fr");
    }

    #[test]
    fn erreurs_en_francais() {
        assert!(
            MailError::Auth
                .to_string()
                .contains("mot de passe d'application")
        );
        assert!(
            MailError::Connection
                .to_string()
                .contains("connexion Internet")
        );
        assert_eq!(
            MailError::Other("x".into()).to_string(),
            "Envoi impossible : x"
        );
    }
}
