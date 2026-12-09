//! Les données métier (patients, consultations, factures…), sans aucune
//! dépendance à l'interface graphique.

pub mod cabinet;
pub mod clinical;
pub mod consultation;
pub mod document;
pub mod flags;
pub mod image;
pub mod invoice;
pub mod invoice_email;
pub mod money;
pub mod name;
pub mod pain;
pub mod patient;
pub mod practitioner;
pub mod questionnaire;
pub mod search;
pub mod settings;
pub mod template;
pub mod template_examples;
pub mod text;

pub use cabinet::Cabinet;
pub use consultation::Consultation;
pub use invoice::Invoice;
pub use money::Amount;
pub use patient::Patient;
pub use practitioner::Practitioner;
pub use settings::Settings;
