//! Les praticiens (utilisateurs du logiciel).
//!
//! Chaque praticien a son identité, son mot de passe (géré à part, voir
//! `auth.rs` et `db/practitioners.rs`) et son **profil** : tarifs, mentions
//! de facture, tampon, signature, thème, cabinet par défaut. Le profil est
//! stocké en JSON, comme l'étaient les paramètres : on peut y ajouter un
//! réglage sans migration de base.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::money::Amount;
use super::name;

/// Un tarif prédéfini (« Enfant », « Partenariat Be Good Fitness »…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rate {
    /// Nom court, affiché sur le bouton de choix à la facturation.
    pub name: String,
    /// Désignation de l'acte imprimée sur la facture.
    pub label: String,
    pub amount: Amount,
}

impl Rate {
    pub fn standard() -> Self {
        Self {
            name: "Consultation".into(),
            label: "Consultation d'ostéopathie".into(),
            amount: Amount(6000),
        }
    }
}

/// Les réglages propres à un praticien.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// « Ostéopathe D.O. »
    pub title: String,
    /// Libellé de l'identifiant professionnel (« N° ADELI », « N° RPPS »).
    pub professional_id_label: String,
    pub professional_id: String,
    pub email: String,

    /// Les tarifs proposés à la facturation (au moins un).
    pub rates: Vec<Rate>,
    /// Position dans `rates` du tarif proposé par défaut.
    pub default_rate: usize,
    /// Mentions en bas de facture.
    pub invoice_footer: String,
    /// Numéro à partir duquel reprendre la numérotation de l'année en cours
    /// (utile si l'on arrive d'un autre logiciel en cours d'année).
    pub invoice_start_number: i64,

    /// Numéros (table `images`) du tampon et de la signature.
    pub stamp_image: Option<i64>,
    pub signature_image: Option<i64>,

    /// Thème de l'interface (code stable : « clair », « gruvbox »…).
    pub theme: String,
    /// Teinte d'accent préférée (code stable : « vert », « lavande »…) ;
    /// vide = jamais choisie, donc l'accent d'origine du thème. Elle reste
    /// enregistrée quand on change de thème, même si le nouveau thème ne la
    /// propose pas. Voir `theme::Look`.
    pub accent: String,
    /// Animations de l'interface : « normales » ou « aucune ». Un texte
    /// plutôt qu'une énumération, comme `theme` : une valeur inconnue (version
    /// future) ne doit pas empêcher de lire tout le profil. Voir
    /// [`Profile::animations_enabled`].
    pub animations: String,
    /// Cabinet ouvert par défaut à la connexion.
    pub default_cabinet: Option<i64>,

    /// Reprise de la numérotation après un import (voir `InvoiceResume`).
    pub invoice_resume: Option<InvoiceResume>,

    /// Messagerie d'envoi des factures (le mot de passe est dans le trousseau).
    pub mail: crate::mail::MailSettings,
}

/// Après l'import d'une base d'un autre logiciel : pendant l'année `year`,
/// la prochaine facture ne peut pas porter un numéro inférieur à `next`
/// (« 2026-10235 » pour une dernière facture LibreOsteo « F10234 »). Au
/// 1er janvier suivant, la numérotation repart normalement à 0001.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceResume {
    pub year: i32,
    pub next: i64,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            title: "Ostéopathe D.O.".into(),
            professional_id_label: "N° ADELI".into(),
            professional_id: String::new(),
            email: String::new(),
            rates: vec![Rate::standard()],
            default_rate: 0,
            invoice_footer: "TVA non applicable, article 261-4-1° du CGI.".into(),
            invoice_start_number: 1,
            stamp_image: None,
            signature_image: None,
            theme: "clair".into(),
            accent: String::new(),
            animations: ANIMATIONS_ON.into(),
            default_cabinet: None,
            invoice_resume: None,
            mail: crate::mail::MailSettings::default(),
        }
    }
}

/// Codes du réglage `Profile::animations`.
pub const ANIMATIONS_ON: &str = "normales";
pub const ANIMATIONS_OFF: &str = "aucune";

impl Profile {
    /// Les animations sont actives sauf si le praticien a choisi « aucune »
    /// (valeur absente ou inconnue : actives).
    pub fn animations_enabled(&self) -> bool {
        self.animations != ANIMATIONS_OFF
    }

    /// Remet le profil d'aplomb après lecture : au moins un tarif, et un
    /// tarif par défaut valide.
    pub fn normalize(mut self) -> Self {
        if self.rates.is_empty() {
            self.rates.push(Rate::standard());
        }
        if self.default_rate >= self.rates.len() {
            self.default_rate = 0;
        }
        self
    }

    /// Le tarif proposé par défaut.
    pub fn default_rate(&self) -> Rate {
        self.rates
            .get(self.default_rate)
            .cloned()
            .unwrap_or_else(Rate::standard)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Practitioner {
    pub id: Option<i64>,
    pub first_name: String,
    pub family_name: String,
    /// Faux pour un praticien repris d'une ancienne version : il devra
    /// choisir son mot de passe à sa première connexion.
    pub has_password: bool,
    pub profile: Profile,
    /// Administrateur : seul à pouvoir toucher aux réglages communs
    /// (cabinets, praticiens, sauvegardes, import). Colonne `is_admin`,
    /// jamais dans le profil, que le praticien modifie lui-même.
    pub is_admin: bool,
    /// Date du retrait (le praticien a quitté le cabinet) ; `None` = actif.
    /// Un praticien retiré ne peut plus se connecter, mais ses consultations
    /// et factures restent.
    pub retired_at: Option<NaiveDateTime>,
}

impl Practitioner {
    pub fn new(first_name: &str, family_name: &str) -> Self {
        Self {
            id: None,
            first_name: first_name.trim().to_string(),
            family_name: family_name.trim().to_string(),
            has_password: false,
            profile: Profile::default(),
            is_admin: false,
            retired_at: None,
        }
    }

    /// Le praticien peut-il encore se connecter ?
    pub fn is_active(&self) -> bool {
        self.retired_at.is_none()
    }

    /// « Camille DUPONT » (voir `model::name`).
    pub fn full_name(&self) -> String {
        name::document(&self.first_name, &self.family_name)
    }

    /// « C. DUPONT » : pour les espaces restreints (menu latéral).
    pub fn short_name(&self) -> String {
        let family = name::family(&self.family_name);
        match name::given(&self.first_name).chars().next() {
            Some(initial) => format!("{initial}. {family}"),
            None => family,
        }
    }

    pub fn initials(&self) -> String {
        self.first_name
            .chars()
            .take(1)
            .chain(self.family_name.chars().take(1))
            .collect::<String>()
            .to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nom_du_praticien_a_la_francaise() {
        let p = Practitioner::new("camille", "dupont");
        assert_eq!(p.full_name(), "Camille DUPONT");
        assert_eq!(p.short_name(), "C. DUPONT");
        let sans_prenom = Practitioner::new("", "dupont");
        assert_eq!(sans_prenom.full_name(), "DUPONT");
        assert_eq!(sans_prenom.short_name(), "DUPONT");
    }

    #[test]
    fn l_accent_est_lu_et_garde() {
        // Profil d'avant les accents : accent d'origine.
        let p: Profile = serde_json::from_str(r#"{"theme":"nord"}"#).unwrap();
        assert_eq!(p.accent, "");
        let p: Profile =
            serde_json::from_str(r#"{"theme":"catppuccin-latte","accent":"vert"}"#).unwrap();
        assert_eq!(p.accent, "vert");
        let back: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.accent, "vert");
    }

    #[test]
    fn un_ancien_profil_sans_reglage_garde_les_animations() {
        let p: Profile = serde_json::from_str(r#"{"theme":"nord"}"#).unwrap();
        assert!(p.animations_enabled());
        assert_eq!(p.theme, "nord");
        let p: Profile = serde_json::from_str(r#"{"animations":"futur"}"#).unwrap();
        assert!(p.animations_enabled());
    }

    #[test]
    fn le_choix_aucune_est_conserve() {
        let p = Profile {
            animations: ANIMATIONS_OFF.into(),
            ..Profile::default()
        };
        let back: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(!back.animations_enabled());
    }

    #[test]
    fn noms() {
        let p = Practitioner::new(" Camille ", "Dupont");
        assert_eq!(p.full_name(), "Camille DUPONT");
        assert_eq!(p.short_name(), "C. DUPONT");
        assert_eq!(p.initials(), "CD");
    }

    #[test]
    fn profil_normalise() {
        let p = Profile {
            rates: vec![],
            default_rate: 5,
            ..Profile::default()
        }
        .normalize();
        assert_eq!(p.rates.len(), 1);
        assert_eq!(p.default_rate, 0);
    }
    /// Un profil enregistré par une version plus ancienne, avec une option
    /// retirée depuis (`vim_keys`), se relit sans erreur et à l'identique :
    /// la clé inconnue est ignorée.
    #[test]
    fn ancien_profil_avec_option_retiree_se_lit() {
        let original = Profile {
            theme: "gruvbox".into(),
            professional_id: "123456789".into(),
            invoice_start_number: 42,
            stamp_image: Some(7),
            ..Profile::default()
        };
        let mut json = serde_json::to_value(&original).unwrap();
        json.as_object_mut()
            .unwrap()
            .insert("vim_keys".into(), serde_json::Value::Bool(true));
        let read: Profile = serde_json::from_value(json).unwrap();
        assert_eq!(read, original);
    }
}
