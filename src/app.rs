//! Le « cerveau » de l'application, selon l'architecture Elm utilisée par Iced :
//!
//!   État (`Osteo`) ──view──▶ Interface ──clic/saisie──▶ `Message`
//!        ▲                                                  │
//!        └──────────────────────update──────────────────────┘
//!
//! L'interface ne modifie jamais l'état directement : elle émet des
//! `Message`, et seule `update` a le droit de changer l'état.
//!
//! L'application a trois écrans (`Screen`) : le premier démarrage (création
//! du premier praticien et du premier cabinet), la connexion, puis
//! l'application elle-même, une fois un praticien connecté (`Session`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate, NaiveDateTime, Timelike};
use iced::widget::{container, row, space};
use iced::{Element, Length, Subscription, Task, Theme};

use crate::backup;
use crate::db::{self, BackupInfo, Db, NewInvoice};
use crate::import::{self, ImportOptions, ImportPlan};
use crate::invoicing::{
    self, Filter, InvoicePeriod, Pager, PagerMessage, PagerTarget, PeriodKind, Selection,
};
use crate::mail::secrets::SecretStore;
use crate::mail::{self, Account, MailError, Mailer, OutgoingMail};
use crate::model::consultation::{Kind, Visit};
use crate::model::document::{self, Document, DocumentFile};
use crate::model::image::{ImageFormat, StoredImage};
use crate::model::invoice::{Issuer, PatientSnapshot, PaymentMethod, Snapshot};
use crate::model::invoice_email::{EmailStatus, InvoiceEmail};
use crate::model::patient::list_order;
use crate::model::practitioner::Profile;
use crate::model::search::SearchQuery;
use crate::model::template::Template;
use crate::model::{Cabinet, Consultation, Invoice, Patient, Practitioner, Settings};
use crate::pdf;
use crate::stats;
use crate::theme::Look;
#[cfg(test)]
use crate::theme::{Hue, ThemeName};
use crate::ui;
use crate::ui::admin::{AdminForm, AdminMessage};
use crate::ui::auth::{AuthMessage, LoginForm, SetupForm, cabinet_choices};
use crate::ui::billing::{Billing, BillingMessage, Choice, ClosingForm, ClosingMode};
use crate::ui::calendar::{Calendar, CalendarMessage};
use crate::ui::consultation_editor::{ConsultationEditor, EditorMessage, TestKey};
use crate::ui::dashboard::{Dashboard, DashboardMessage};
use crate::ui::delete_patient::{DeleteForm, DeleteMessage};
use crate::ui::document_form::{DocumentForm, DocumentMessage};
use crate::ui::history_form::{HistoryForm, HistoryMessage};
use crate::ui::import_view::{ImportMessage, ImportScreen};
use crate::ui::layout::Layout;
use crate::ui::patient_form::{FormMessage, PatientForm};
use crate::ui::patient_view::{Dossier, Tab};
use crate::ui::profile_view::{
    ImagePreview, ProfileForm, ProfileMessage, ProfileStatus, Section, Slot,
};
use crate::ui::questionnaire_dialog::{DialogAction, DialogMessage, QuestionnaireDialog};
use crate::ui::send_invoice::{SendForm, SendMessage};
use crate::ui::settings_view::{
    BackupStatus, CabinetEditor, SettingsData, SettingsForm, SettingsMessage,
};
use crate::ui::sidebar::UserBlock;
use crate::ui::templates_view::{TemplateForm, TemplatesMessage};
use crate::ui::test_sheet::{SheetAction, SheetMessage, TestSheet};
use crate::ui::toast::{ToastKind, Toasts};
use crate::window_state::{self, WindowState};

/// Délai entre deux enregistrements automatiques d'une consultation.
const AUTOSAVE_EVERY: Duration = Duration::from_secs(2);

/// Les grandes sections de l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Patients,
    Invoices,
    Templates,
    Settings,
    /// « Mon profil », ouvert depuis le menu du praticien (pas dans la liste).
    Profile,
}

impl Page {
    /// Les pages du menu latéral, dans l'ordre.
    pub const ALL: [Page; 5] = [
        Page::Dashboard,
        Page::Patients,
        Page::Invoices,
        Page::Templates,
        Page::Settings,
    ];

    /// L'icône de la page dans le menu latéral.
    pub fn icon(self) -> ui::Icon {
        match self {
            Page::Dashboard => ui::Icon::Dashboard,
            Page::Patients => ui::Icon::Patients,
            Page::Invoices => ui::Icon::Invoices,
            Page::Templates => ui::Icon::Templates,
            Page::Settings | Page::Profile => ui::Icon::Settings,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Tableau de bord",
            Page::Patients => "Patients",
            Page::Invoices => "Factures",
            Page::Templates => "Modèles de consultation",
            Page::Settings => "Paramètres",
            Page::Profile => "Mon profil",
        }
    }
}

/// Tout ce qui peut « arriver » dans l'application.
#[derive(Debug, Clone)]
pub enum Message {
    /// Premier démarrage et connexion.
    Auth(AuthMessage),
    ToggleUserMenu,
    SwitchCabinet(i64),
    /// Retour à l'écran de connexion.
    Lock,
    Navigate(Page),
    /// Page « Tableau de bord ».
    Dashboard(DashboardMessage),
    SearchChanged(String),
    /// La liste des patients a défilé.
    PatientListScrolled(ui::patient_list::Scroll),
    PatientSelected(i64),
    /// « ‹ Patients » : revenir à la recherche de patients.
    ShowPatientList,
    /// Le trousseau a été lu au démarrage pour ce praticien (connexion sans
    /// saisie, spec 004).
    AutoUnlockRead(i64, Result<Option<String>, mail::secrets::SecretError>),
    /// « Saisir mon mot de passe » pendant l'ouverture : on n'attend pas le
    /// trousseau.
    SkipAutoUnlock,
    /// Ctrl K, de n'importe où : la recherche de patients.
    OpenPatientSearch,
    /// ↑ / ↓ dans la recherche : la ligne mise en avant monte ou descend.
    SearchMove(i32),
    /// Une touche de la grille des tests cliniques (aucun champ n'a le focus).
    TestKey(TestKey),
    /// Entrée dans la barre de recherche : ouvrir la ligne mise en avant.
    SearchSubmit,
    TabSelected(Tab),
    NewPatient,
    EditPatient,
    /// Messages internes au formulaire patient.
    Form(FormMessage),
    EditHistory,
    History(HistoryMessage),
    // Onglet « Documents » du dossier patient.
    AddDocument,
    /// Fichier choisi dans le dialogue : son nom et son contenu.
    DocumentPicked(Option<(String, Vec<u8>)>),
    /// Messages internes au formulaire d'un document.
    Document(DocumentMessage),
    EditDocument(i64),
    OpenDocument(i64),
    AskDeleteDocument(i64),
    AbortDeleteDocument,
    ConfirmDeleteDocument(i64),
    NewConsultation,
    ConsultationSelected(i64),
    Editor(EditorMessage),
    /// Tic de la minuterie d'enregistrement automatique.
    Autosave,
    /// Panneau de facturation sous la consultation.
    Billing(BillingMessage),
    /// Page « Mon profil ».
    Profile(ProfileMessage),
    /// Page « Paramètres ».
    Settings(SettingsMessage),
    /// Page « Modèles de consultation ».
    Templates(TemplatesMessage),
    // Page « Factures ».
    InvoiceFilter(Filter),
    InvoicePeriodKind(PeriodKind),
    /// Mois / année précédent (-1) ou suivant (+1).
    InvoicePeriodShift(i32),
    InvoicePeriodToday,
    Calendar(CalendarMessage),
    /// Case « Uniquement les encaissements ».
    CashedOnly(bool),
    ExportCsv {
        anonymized: bool,
    },
    CsvSaveTo(Option<PathBuf>, bool),
    OpenInvoicePdf(i64),
    /// « Marquer payée » : propose les moyens de paiement.
    AskInvoicePayment(i64),
    MarkInvoicePaid(i64, PaymentMethod),
    AbortInvoicePayment,
    AskCancelInvoice(i64),
    ConfirmCancelInvoice(i64),
    AbortCancelInvoice,
    /// Pagination de la page « Factures » ou de l'onglet « Factures » du patient.
    Pager(PagerTarget, PagerMessage),
    // Résultats des boîtes de dialogue de fichiers (asynchrones).
    ExportTo(Option<PathBuf>),
    RestoreChosen(Option<PathBuf>),
    BackupDirChosen(Option<PathBuf>),
    ImageChosen(Slot, Option<PathBuf>),
    // Import d'une base d'un autre logiciel.
    Import(ImportMessage),
    ImportFolderChosen(Option<PathBuf>),
    ImportAnalyzed(Result<Arc<ImportPlan>, String>),
    ImportReportSaveTo(Option<PathBuf>),
    LoadDemo,
    /// Croix d'une notification.
    DismissToast(u64),
    /// Minuterie des notifications : retire les informations expirées.
    ToastTick(Instant),
    /// Une image à dessiner pendant une animation (voir `ui::motion`).
    Frame(Instant),
    /// Le pointeur entre sur une icône du rail, ou en sort (`None`).
    RailHover(Option<Page>),
    /// L'utilisateur ferme la fenêtre.
    CloseRequested,
    /// La fenêtre a changé de taille (pixels logiques).
    WindowResized(iced::Size),
    /// Taille de l'écran, demandée au démarrage.
    MonitorSize(iced::window::Id, Option<iced::Size>),
    /// Dernière étape de la fermeture : la fenêtre était-elle maximisée ?
    Quit {
        maximized: bool,
    },
    /// Tab / Maj+Tab : champ de saisie suivant ou précédent.
    FocusNext,
    FocusPrevious,
    /// Échap : ferme la fenêtre ouverte.
    Escape,
    // Envoi des factures par e-mail.
    OpenSendInvoice(i64),
    SendForm(SendMessage),
    /// Suppression du patient affiché (RGPD).
    DeletePatient(DeleteMessage),
    /// Fenêtre de saisie d'un questionnaire.
    Questionnaire(DialogMessage),
    TestSheet(SheetMessage),
    /// Administration : statut, retrait d'un praticien, suppression d'un
    /// cabinet (réservé aux administrateurs).
    Admin(AdminMessage),
    /// Page « Factures » : celles du praticien connecté (`None`) ou, pour un
    /// administrateur, celles d'un praticien retiré.
    InvoiceOwner(Option<i64>),
    InvoiceSent {
        invoice_id: i64,
        recipient: String,
        result: Result<(), MailError>,
    },
    /// Résultat de l'e-mail d'essai (Mon profil).
    MailTested(Result<(), MailError>),
}

/// Les dossiers où l'application écrit des fichiers.
pub struct Dirs {
    /// PDF des factures.
    pub invoices: PathBuf,
    /// Sauvegardes automatiques (si aucun dossier n'est choisi dans les paramètres).
    pub backups: PathBuf,
    /// Copies des documents patients, écrites pour être ouvertes par les
    /// applications du système (lecteur PDF, visionneuse d'images).
    pub documents: PathBuf,
    /// Taille de la fenêtre retenue (`fenetre.json`, à côté de la base).
    pub window_state: PathBuf,
}

/// L'écran affiché.
enum Screen {
    /// Aucun praticien : on crée le premier, et son cabinet.
    Setup(SetupForm),
    Login(LoginForm),
    /// L'application, un praticien étant connecté.
    Main,
}

/// Le praticien connecté et le cabinet où il travaille.
struct Session {
    practitioner: Practitioner,
    cabinet: Option<Cabinet>,
}

/// Ce que `sync_motion` compare avant et après un message.
#[derive(Debug, Clone, Copy)]
struct MotionWatch {
    main: bool,
    page: Page,
    user_menu_open: bool,
    dialog_open: bool,
}

/// L'état complet de l'application.
pub struct Osteo {
    db: Db,
    dirs: Dirs,
    /// Paramètres globaux (sauvegardes, dernier praticien connecté).
    settings: Settings,
    screen: Screen,
    session: Option<Session>,
    practitioners: Vec<Practitioner>,
    /// Nom court de chaque praticien, pour la chronologie des consultations.
    practitioner_names: HashMap<i64, String>,
    cabinets: Vec<Cabinet>,
    user_menu_open: bool,
    /// Thème et teinte d'accent choisis. Pendant un fondu, les couleurs
    /// affichées viennent de `motion` (voir `colors()`).
    theme: Look,
    /// État de toutes les animations.
    motion: ui::motion::Motion,
    /// L'instant de l'image en cours : mis à jour à chaque message, et à
    /// chaque image pendant une animation. Les vues lisent les animations à
    /// cet instant.
    now: Instant,
    page: Page,
    dashboard: Dashboard,
    /// Consultations du praticien connecté, en résumé (pour le tableau de bord).
    visits: Vec<Visit>,
    /// Copie en mémoire de la table `patients` (commune à tous les praticiens).
    patients: Vec<Patient>,
    /// Date de dernière consultation par patient (affichée dans la liste).
    last_visits: HashMap<i64, NaiveDate>,
    search: String,
    patient_scroll: ui::patient_list::Scroll,
    /// Identifiant du patient ouvert, s'il y en a un.
    selected: Option<i64>,
    tab: Tab,
    /// Consultations du patient ouvert, de la plus récente à la plus ancienne.
    consultations: Vec<Consultation>,
    /// Consultation ouverte dans l'éditeur.
    editor: Option<ConsultationEditor>,
    /// Les modèles de consultation du praticien connecté (proposés d'après
    /// le motif, et listés dans la page « Modèles de consultation »).
    templates: Vec<Template>,
    /// Formulaire patient ouvert (création ou modification), s'il y en a un.
    form: Option<PatientForm>,
    /// Antécédents en cours de modification.
    history_form: Option<HistoryForm>,
    /// Documents du patient ouvert (sans leur contenu), du plus récent au plus ancien.
    documents: Vec<Document>,
    /// Document en cours d'ajout ou de modification.
    document_form: Option<DocumentForm>,
    /// Document dont on demande confirmation de la suppression.
    confirm_delete_document: Option<i64>,
    profile_form: Option<ProfileForm>,
    /// Le modèle ouvert dans la page « Modèles de consultation ».
    templates_form: Option<TemplateForm>,
    settings_form: Option<SettingsForm>,
    /// Factures et avoirs **du praticien connecté**, du plus récent au plus ancien.
    invoices: Vec<Invoice>,
    /// Formulaire de clôture ou de facturation de la consultation ouverte
    /// (« Facturée » avec le brouillon de facture, ou « Non facturée »).
    closing: Option<ClosingForm>,
    /// Période et filtres de la page Factures.
    invoice_selection: Selection,
    /// Calendrier de la période personnalisée.
    calendar: Calendar,
    /// Facture dont on demande confirmation de l'annulation (page « Factures »
    /// comme onglet patient : une seule à la fois).
    confirm_cancel: Option<i64>,
    /// Facture dont on choisit le moyen de paiement avant de l'encaisser.
    confirm_paid: Option<i64>,
    /// Pagination de la page « Factures » et de l'onglet « Factures » du
    /// patient. La taille choisie dure le temps de la session.
    invoice_pager: Pager,
    patient_invoice_pager: Pager,
    /// Date de la dernière sauvegarde automatique et nombre conservé.
    last_backup: Option<NaiveDateTime>,
    backup_count: usize,
    /// `total_changes()` de la base au moment de la dernière sauvegarde.
    changes_at_backup: u64,
    /// Sauvegarde choisie pour être restaurée, en attente de confirmation.
    restore_candidate: Option<(PathBuf, BackupInfo)>,
    /// Aperçus du tampon et de la signature du praticien connecté.
    stamp_preview: Option<ImagePreview>,
    signature_preview: Option<ImagePreview>,
    /// Import d'une base d'un autre logiciel, s'il est en cours.
    import: Option<ImportScreen>,
    /// Envoi des e-mails et trousseau : les vrais en temps normal, des faux
    /// en test (aucun réseau, aucun trousseau réel).
    mailer: Arc<dyn Mailer>,
    secrets: Arc<dyn SecretStore>,
    /// Le trousseau de la connexion sans saisie (spec 004).
    login_secrets: Arc<dyn SecretStore>,
    /// Le préfixe des clés de ce trousseau : le chemin absolu de la base.
    db_key: String,
    /// Le trousseau est en cours de lecture au démarrage : « Ouverture… »
    /// s'affiche à la place de l'écran de connexion.
    unlocking: bool,
    /// En test, l'envoi se fait tout de suite au lieu d'un fil à part.
    mail_inline: bool,
    #[cfg(test)]
    fake_mailer: Arc<mail::FakeMailer>,
    /// Fenêtre d'envoi d'une facture, si elle est ouverte.
    send_form: Option<SendForm>,
    /// Fenêtre de suppression du patient affiché, si elle est ouverte.
    delete_form: Option<DeleteForm>,
    /// Fenêtre de saisie d'un questionnaire, si elle est ouverte.
    questionnaire_dialog: Option<QuestionnaireDialog>,
    /// La fiche d'un test clinique ouverte (spec 010).
    test_sheet: Option<TestSheet>,
    /// Fenêtre de confirmation d'une action d'administration, si elle est ouverte.
    admin_form: Option<AdminForm>,
    /// Page « Factures » : praticien retiré dont on affiche les factures
    /// (`None` = celles du praticien connecté), et ces factures.
    invoice_owner: Option<i64>,
    owner_invoices: Vec<Invoice>,
    /// Les praticiens retirés ayant des factures (pour un administrateur).
    retired_owners: Vec<(i64, String)>,
    /// État d'envoi par e-mail des factures du praticien connecté.
    email_statuses: HashMap<i64, EmailStatus>,
    /// Notifications affichées en haut à droite (informations et erreurs).
    /// On n'y ajoute que par `notify` et `notify_error`.
    toasts: Toasts,
    /// Taille de la fenêtre, d'où se déduit la disposition (`Osteo::layout`).
    window_size: iced::Size,
    /// La taille retenue, lue au démarrage et réécrite à la fermeture.
    window_state: WindowState,
    /// La recherche de patients est affichée à la place du dossier ouvert
    /// (« ‹ Patients », Ctrl K, icône Patients).
    patient_list_requested: bool,
    /// La ligne mise en avant dans la recherche (index dans
    /// `visible_patients`), ouverte par Entrée.
    highlighted: Option<usize>,
    /// Les patients ouverts pendant la session, le plus récent en tête
    /// (6 au plus, sans doublon). Vidé au verrouillage.
    recent: Vec<i64>,
    /// Le nombre de consultations de chaque patient, et s'il en a une en cours.
    consultation_counts: HashMap<i64, db::ConsultationCount>,
}

/// Le nombre de patients proposés dans « Ouverts récemment ».
const RECENT_MAX: usize = 6;

impl Osteo {
    /// L'application, et la tâche lancée au démarrage (vérifier que la
    /// fenêtre retenue tient dans l'écran).
    pub fn new() -> (Self, Task<Message>) {
        // Sans base de données, l'application ne peut rien faire : on
        // s'arrête avec un message explicite.
        let db = Db::open_default().unwrap_or_else(|e| {
            panic!("Impossible d'ouvrir la base {:?} : {e}", db::default_path())
        });
        let mut app = Self::with_db(
            db,
            Dirs {
                invoices: pdf::default_dir(),
                backups: backup::default_dir(),
                documents: std::env::temp_dir().join("osteo-documents"),
                window_state: window_state::path_next_to(&db::default_path()),
            },
        );
        // Le curseur d'emblée dans le mot de passe : on se connecte au clavier.
        // Et, en arrière-plan, la lecture du trousseau (connexion sans saisie).
        let unlock = app.auto_unlock_task();
        app.unlocking = matches!(
            &app.screen,
            Screen::Login(LoginForm {
                selected: Some(_),
                ..
            })
        );
        let app_focus = Task::batch([app.focus_login(), unlock]);
        // `then` enchaîne une tâche qui dépend du résultat de la première.
        let check_screen = iced::window::latest().then(|id| match id {
            Some(id) => {
                iced::window::monitor_size(id).map(move |screen| Message::MonitorSize(id, screen))
            }
            None => Task::none(),
        });
        (app, Task::batch([check_screen, app_focus]))
    }

    /// Construit l'application sur une base donnée (une base en mémoire
    /// pour les tests, par exemple).
    fn with_db(db: Db, dirs: Dirs) -> Self {
        let settings = db.settings().unwrap_or_default();
        let window_state = WindowState::load(&dirs.window_state);
        #[cfg(test)]
        let fake_mailer = Arc::new(mail::FakeMailer::default());
        #[cfg(test)]
        let (mailer, secrets, mail_inline): (Arc<dyn Mailer>, Arc<dyn SecretStore>, bool) = (
            fake_mailer.clone(),
            Arc::new(mail::secrets::MemorySecrets::default()),
            true,
        );
        // La connexion sans saisie : un trousseau à part, et des clés propres
        // à la base (une base d'essai n'a jamais celles de la vraie).
        #[cfg(test)]
        let (login_secrets, db_key): (Arc<dyn SecretStore>, String) = (
            Arc::new(mail::secrets::MemorySecrets::default()),
            "memoire".into(),
        );
        #[cfg(not(test))]
        let (login_secrets, db_key): (Arc<dyn SecretStore>, String) = {
            let path = db::default_path();
            let path = std::path::absolute(&path).unwrap_or(path);
            (
                Arc::new(mail::secrets::KeyringStore::new(
                    mail::secrets::LOGIN_SERVICE,
                )),
                path.display().to_string(),
            )
        };
        #[cfg(not(test))]
        let (mailer, secrets, mail_inline): (Arc<dyn Mailer>, Arc<dyn SecretStore>, bool) = (
            Arc::new(mail::SmtpMailer),
            Arc::new(mail::secrets::KeyringStore::new(
                mail::secrets::MAIL_SERVICE,
            )),
            false,
        );
        let mut app = Self {
            db,
            dirs,
            settings,
            screen: Screen::Setup(SetupForm::default()),
            session: None,
            practitioners: Vec::new(),
            practitioner_names: HashMap::new(),
            cabinets: Vec::new(),
            user_menu_open: false,
            theme: Look::default(),
            motion: ui::motion::Motion::default(),
            now: Instant::now(),
            page: Page::Patients,
            dashboard: Dashboard::new(Local::now().date_naive()),
            visits: Vec::new(),
            patients: Vec::new(),
            last_visits: HashMap::new(),
            search: String::new(),
            patient_scroll: ui::patient_list::Scroll::default(),
            window_size: iced::Size::new(window_state.width, window_state.height),
            window_state,
            patient_list_requested: false,
            highlighted: None,
            recent: Vec::new(),
            consultation_counts: HashMap::new(),
            selected: None,
            tab: Tab::default(),
            consultations: Vec::new(),
            editor: None,
            templates: Vec::new(),
            form: None,
            history_form: None,
            documents: Vec::new(),
            document_form: None,
            confirm_delete_document: None,
            profile_form: None,
            templates_form: None,
            settings_form: None,
            invoices: Vec::new(),
            closing: None,
            invoice_selection: Selection::new(Local::now().date_naive()),
            calendar: Calendar::new(Local::now().date_naive()),
            confirm_cancel: None,
            confirm_paid: None,
            invoice_pager: Pager::default(),
            patient_invoice_pager: Pager::default(),
            last_backup: None,
            backup_count: 0,
            changes_at_backup: 0,
            restore_candidate: None,
            stamp_preview: None,
            signature_preview: None,
            import: None,
            mailer,
            secrets,
            login_secrets,
            db_key,
            unlocking: false,
            mail_inline,
            #[cfg(test)]
            fake_mailer,
            send_form: None,
            delete_form: None,
            questionnaire_dialog: None,
            test_sheet: None,
            admin_form: None,
            invoice_owner: None,
            owner_invoices: Vec::new(),
            retired_owners: Vec::new(),
            email_statuses: HashMap::new(),
            toasts: Toasts::default(),
        };
        app.reload_people();
        app.reload_patients();
        app.refresh_backup_status();
        app.changes_at_backup = app.db.total_changes();
        // Sauvegarde de démarrage si la dernière est trop ancienne (et s'il y
        // a quelque chose à sauvegarder).
        if !app.patients.is_empty()
            && backup::is_due(app.last_backup, Local::now().naive_local())
            && let Err(e) = app.auto_backup()
        {
            app.notify_error(format!("Sauvegarde automatique impossible : {e}"));
        }
        app.show_login();
        app
    }

    /// Les sources d'événements extérieurs, recalculées après chaque `update`.
    ///
    /// La minuterie n'existe que lorsqu'il y a quelque chose à enregistrer :
    /// pas de réveil inutile du programme le reste du temps.
    pub fn subscription(&self) -> Subscription<Message> {
        let dirty = self.editor.as_ref().is_some_and(|e| e.dirty);
        let autosave = if dirty {
            iced::time::every(AUTOSAVE_EVERY).map(|_| Message::Autosave)
        } else {
            Subscription::none()
        };
        let close = iced::window::close_requests().map(|_| Message::CloseRequested);
        let resize = iced::window::resize_events().map(|(_, size)| Message::WindowResized(size));
        let tab = iced::event::listen_with(ui::focus::key_to_message);
        // La minuterie des notifications ne tourne que s'il y a une
        // information à faire disparaître (les erreurs restent).
        let toasts = if self.toasts.has_expiring() {
            iced::time::every(ui::toast::TOAST_TICK).map(Message::ToastTick)
        } else {
            Subscription::none()
        };
        // L'horloge des images ne tourne que pendant une animation : au
        // repos, l'application ne redessine rien.
        let frames = if self.wants_frames() {
            iced::window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        Subscription::batch([autosave, close, resize, tab, toasts, frames])
    }

    /// Faut-il recevoir une image à chaque rafraîchissement de l'écran ?
    fn wants_frames(&self) -> bool {
        self.motion.is_animating(self.now)
            || self.toasts.is_animating(self.now)
            || self
                .editor
                .as_ref()
                .is_some_and(|e| e.is_animating(self.now))
    }

    /// Les couleurs à afficher (celles d'un fondu de thème en cours, sinon
    /// celles du thème choisi).
    fn colors(&self) -> &'static crate::theme::Colors {
        self.motion.palette(self.theme, self.now)
    }

    /// Ce que les animations surveillent, avant un message (voir
    /// `sync_motion`).
    fn motion_watch(&self) -> MotionWatch {
        MotionWatch {
            main: matches!(self.screen, Screen::Main),
            page: self.page,
            user_menu_open: self.user_menu_open,
            dialog_open: self.dialog_open(),
        }
    }

    /// Une fenêtre modale est-elle ouverte ?
    fn dialog_open(&self) -> bool {
        self.questionnaire_dialog.is_some()
            || self.test_sheet.is_some()
            || self.send_form.is_some()
            || self.admin_form.is_some()
            || self.delete_form.is_some()
    }

    /// Lance les animations d'après ce qui vient de changer. Centraliser ici
    /// évite d'appeler `motion` à chacun des endroits qui changent de page
    /// ou ferment le menu.
    fn sync_motion(&mut self, before: MotionWatch) {
        let now = self.now;
        let enabled = self
            .session
            .as_ref()
            .is_none_or(|s| s.practitioner.profile.animations_enabled());
        if enabled != self.motion.enabled() {
            self.motion.set_enabled(enabled);
        }
        self.toasts.set_animated(enabled);
        let after = self.motion_watch();
        if !after.main {
            // Écran de connexion : rien ne doit rester de la session.
            if before.main {
                self.motion.reset();
            }
            return;
        }
        if !before.main {
            // Ouverture de session : tout est déjà en place, sans mouvement.
            self.motion.place_rail(self.page);
            self.motion.user_menu(self.user_menu_open, now);
            self.motion.reset();
            return;
        }
        if after.page != before.page && Page::ALL.contains(&after.page) {
            if Page::ALL.contains(&before.page) {
                self.motion.navigate(after.page, now);
            } else {
                // Depuis « Mon profil » (hors du rail) : pas de glissement.
                self.motion.place_rail(after.page);
            }
        }
        if after.user_menu_open != before.user_menu_open {
            self.motion.user_menu(after.user_menu_open, now);
        }
        if after.dialog_open && !before.dialog_open {
            self.motion.dialog_opened(now);
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        if let Message::Frame(at) = message {
            self.now = self.now.max(at);
        }
        self.tell_editor_motion();
        let before = self.motion_watch();
        let task = self.handle(message);
        self.sync_motion(before);
        self.tell_editor_motion();
        task
    }

    /// L'éditeur de consultation anime lui-même ses groupes de drapeaux : il
    /// a besoin de l'instant et du réglage.
    fn tell_editor_motion(&mut self) {
        let (now, animated) = (self.now, self.motion.enabled());
        if let Some(editor) = &mut self.editor {
            editor.set_motion(now, animated);
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        // Les droits d'abord : un message refusé ne change rien d'autre que le
        // message d'erreur (les boutons sont masqués, mais on ne s'y fie pas).
        if let Some(refusal) = self.refusal(&message) {
            self.notify_error(refusal.into());
            return Task::none();
        }
        match message {
            Message::Auth(message) => {
                let select = matches!(message, AuthMessage::LoginSelect(_));
                self.update_auth(message);
                if select {
                    return self.focus_login();
                }
            }
            Message::ToggleUserMenu => self.user_menu_open = !self.user_menu_open,
            Message::SwitchCabinet(id) => self.switch_cabinet(id),
            Message::Lock => {
                self.lock();
                return self.focus_login();
            }

            Message::Navigate(page) => {
                self.save_editor();
                // L'icône « Patients » mène toujours à la recherche, même
                // avec un dossier ouvert (on y revient par les récents).
                self.patient_list_requested = page == Page::Patients;
                self.confirm_cancel = None;
                self.confirm_paid = None;
                self.user_menu_open = false;
                // On repart des données enregistrées, sauf s'il reste des
                // modifications en attente : on ne les jette pas en silence.
                if page == Page::Settings
                    && !self
                        .settings_form
                        .as_ref()
                        .is_some_and(|f| f.has_unsaved_changes())
                {
                    self.settings_form = Some(SettingsForm::new(&self.settings));
                }
                if page == Page::Profile
                    && !self
                        .profile_form
                        .as_ref()
                        .is_some_and(|f| f.has_unsaved_changes())
                    && let Some(session) = &self.session
                {
                    let mut form = ProfileForm::new(&session.practitioner);
                    form.mail_password_known =
                        self.mail_password_known(&session.practitioner.profile.mail);
                    if let Some(id) = session.practitioner.id {
                        form.set_auto_unlock_known(matches!(
                            self.login_secrets.get(&self.login_key(id)),
                            Ok(Some(_))
                        ));
                    }
                    self.profile_form = Some(form);
                }
                if page == Page::Dashboard {
                    self.refresh_dashboard();
                }
                // Premier passage : on ouvre le premier modèle de la liste.
                if page == Page::Templates && self.templates_form.is_none() {
                    self.templates_form = self.templates.first().cloned().map(TemplateForm::new);
                }
                self.page = page;
                if page == Page::Patients {
                    // Clôtures et nouvelles séances : chiffres du tableau à jour.
                    self.reload_last_visits();
                    return self.focus_search();
                }
            }
            Message::Dashboard(message) => return self.update_dashboard(message),
            Message::SearchChanged(query) => {
                self.search = query;
                // La première ligne est mise en avant : Entrée l'ouvre.
                self.highlighted = (!self.search.trim().is_empty()).then_some(0);
                // Nouvelle recherche : le surlignage repart d'en haut, sans glisser.
                self.motion.place_search(0);
                // On écrit ailleurs que dans la consultation : plus de champ
                // à refocaliser au redimensionnement.
                if let Some(editor) = &mut self.editor {
                    editor.last_field = None;
                }
                // Nouvelle recherche : on repart du haut de la liste.
                self.patient_scroll.offset = 0.0;
                return iced::widget::operation::snap_to(
                    ui::patient_list::LIST_ID,
                    iced::widget::operation::RelativeOffset::START,
                );
            }
            Message::PatientListScrolled(scroll) => self.patient_scroll = scroll,
            Message::ShowPatientList => {
                // Comme tout départ de la consultation affichée.
                self.save_editor();
                self.patient_list_requested = true;
                self.reload_last_visits();
                // La liste est reconstruite : on la remet où elle était.
                return Task::batch([
                    iced::widget::operation::scroll_to(
                        ui::patient_list::LIST_ID,
                        iced::widget::operation::AbsoluteOffset {
                            x: None,
                            y: Some(self.patient_scroll.offset),
                        },
                    ),
                    self.focus_search(),
                ]);
            }
            Message::AutoUnlockRead(id, read) => return self.auto_unlock(id, read),
            Message::SkipAutoUnlock => {
                self.unlocking = false;
                return self.focus_login();
            }
            Message::OpenPatientSearch => {
                // Avant la connexion, rien à chercher.
                if matches!(self.screen, Screen::Main) {
                    return self.update(Message::Navigate(Page::Patients));
                }
            }
            Message::SearchMove(step) => {
                if self.page == Page::Patients && self.search_shown() {
                    return self.move_highlight(step);
                }
                if self.consultation_shown() {
                    return self.update(Message::TestKey(TestKey::Move(step)));
                }
            }
            Message::TestKey(TestKey::Sheet) => {
                if self.consultation_shown()
                    && let Some(code) = self.editor.as_ref().and_then(|e| e.tests_cursor)
                {
                    self.open_test_sheet(code);
                }
            }
            Message::TestKey(key) => {
                if self.consultation_shown() {
                    return self.update(Message::Editor(EditorMessage::TestKey(key)));
                }
            }
            Message::SearchSubmit => {
                let visible = self.visible_patients();
                let pick = self.highlighted.unwrap_or(0);
                if let Some(id) = visible.get(pick).and_then(|p| p.id) {
                    return self.update(Message::PatientSelected(id));
                }
            }
            Message::PatientSelected(id) => {
                // Choisir un patient quitte la recherche pour son dossier.
                self.patient_list_requested = false;
                // Formulaire patient ouvert : on le quitte, en demandant
                // d'abord confirmation si quelque chose a été saisi.
                if let Some(form) = &mut self.form {
                    // Le patient en cours de modification : on retrouve
                    // simplement sa saisie, sans rien demander.
                    if form.is_modified() && form.patient_id() == Some(id) {
                        return Task::none();
                    }
                    if form.is_modified() {
                        form.leaving_for = Some(id);
                        return Task::none();
                    }
                    self.form = None;
                }
                if self.selected != Some(id) {
                    self.open_patient(id);
                }
            }
            Message::TabSelected(tab) => {
                self.save_editor();
                // Un ajout de document en cours est abandonné.
                self.document_form = None;
                self.confirm_delete_document = None;
                self.confirm_cancel = None;
                self.confirm_paid = None;
                self.tab = tab;
            }

            Message::NewPatient => {
                self.patient_list_requested = false;
                self.form = Some(PatientForm::new_patient());
            }
            Message::EditPatient => {
                if let Some(patient) = self.selected_patient() {
                    self.form = Some(PatientForm::edit(patient));
                }
            }
            Message::Form(FormMessage::Cancel) => {
                self.form = None;
            }
            Message::Form(FormMessage::Abandon) => {
                let target = self.form.take().and_then(|f| f.leaving_for);
                if let Some(id) = target
                    && self.selected != Some(id)
                {
                    self.open_patient(id);
                }
            }
            Message::Form(FormMessage::Save) => {
                self.save_form();
            }
            Message::Form(FormMessage::Edit(field, action)) => {
                if let Some(form) = &mut self.form {
                    form.update(FormMessage::Edit(field, action));
                }
            }
            Message::Form(other) => {
                if let Some(form) = &mut self.form {
                    form.update(other);
                }
            }

            Message::EditHistory => {
                if let Some(patient) = self.selected_patient() {
                    self.history_form = Some(HistoryForm::new(patient));
                }
            }
            Message::History(HistoryMessage::Cancel) => {
                self.history_form = None;
            }
            Message::History(HistoryMessage::Save) => {
                self.save_history();
            }
            Message::History(HistoryMessage::Edit(field, action)) => {
                if let Some(form) = &mut self.history_form {
                    form.update(HistoryMessage::Edit(field, action));
                }
            }

            Message::AddDocument => {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Ajouter un document (PDF, JPEG ou PNG)")
                    .add_filter("PDF ou image", &["pdf", "jpg", "jpeg", "png"]);
                // Le dialogue et la lecture du fichier se font en tâche de
                // fond : l'interface ne se fige pas, même pour 20 Mo.
                return Task::perform(
                    async move {
                        let file = dialog.pick_file().await?;
                        Some((
                            file.file_name(),
                            read_at_most(file.path(), document::MAX_SIZE + 1),
                        ))
                    },
                    Message::DocumentPicked,
                );
            }
            Message::DocumentPicked(None) => {}
            Message::DocumentPicked(Some((name, data))) => {
                if self.selected.is_some() {
                    match DocumentFile::from_file_bytes(data) {
                        Ok(file) => {
                            self.confirm_delete_document = None;
                            self.document_form = Some(DocumentForm::new(
                                document::default_name(&name),
                                file,
                                Local::now().date_naive(),
                            ));
                        }
                        Err(e) => self.notify_error(format!("« {name} » refusé : {e}.")),
                    }
                }
            }
            Message::Document(DocumentMessage::Cancel) => {
                self.document_form = None;
            }
            Message::Document(DocumentMessage::Save) => {
                self.save_document();
            }
            Message::Document(DocumentMessage::Description(action)) => {
                if let Some(form) = &mut self.document_form {
                    form.update(DocumentMessage::Description(action));
                }
            }
            Message::Document(other) => {
                if let Some(form) = &mut self.document_form {
                    form.update(other);
                }
            }
            Message::EditDocument(id) => {
                if let Some(doc) = self.documents.iter().find(|d| d.id == id) {
                    self.confirm_delete_document = None;
                    self.document_form = Some(DocumentForm::edit(doc));
                }
            }
            Message::OpenDocument(id) => self.open_document(id),
            Message::AskDeleteDocument(id) => self.confirm_delete_document = Some(id),
            Message::AbortDeleteDocument => self.confirm_delete_document = None,
            Message::ConfirmDeleteDocument(id) => {
                self.confirm_delete_document = None;
                if self.document_form.as_ref().and_then(|f| f.document_id()) == Some(id) {
                    self.document_form = None;
                }
                if let Err(e) = self.db.delete_document(id) {
                    self.notify_error(format!("Suppression impossible : {e}"));
                }
                self.reload_documents();
            }

            Message::NewConsultation => self.new_consultation(),
            Message::ConsultationSelected(id) => {
                if self.editor.as_ref().and_then(|e| e.id()) != Some(id) {
                    self.close_editor();
                    self.open_consultation(id);
                }
            }
            Message::Editor(EditorMessage::Delete) => self.delete_open_consultation(),
            // « Clôturer la consultation » : on ouvre le formulaire de
            // clôture, rien n'est enregistré avant sa validation.
            Message::Editor(EditorMessage::Edit(field, action)) => {
                if let Some(editor) = &mut self.editor {
                    editor.update(EditorMessage::Edit(field, action));
                }
            }
            Message::Editor(EditorMessage::ApplyTemplate(id)) => self.apply_template(id),
            Message::Editor(EditorMessage::OpenQuestionnaire(code)) => {
                // Pas de saisie sur une consultation clôturée.
                if self.editor.as_ref().is_some_and(|e| !e.read_only()) {
                    self.questionnaire_dialog = QuestionnaireDialog::open(code);
                }
            }
            Message::Questionnaire(message) => self.update_questionnaire(message),
            Message::Editor(EditorMessage::OpenTestSheet(code)) => self.open_test_sheet(code),
            Message::TestSheet(message) => {
                if let Some(sheet) = &mut self.test_sheet {
                    match sheet.update(message) {
                        SheetAction::None => {}
                        SheetAction::Close => self.test_sheet = None,
                        SheetAction::Save(result) => {
                            self.test_sheet = None;
                            return self.update(Message::Editor(EditorMessage::TestRecord(result)));
                        }
                    }
                }
            }
            Message::Editor(EditorMessage::ReasonSubmitted) => {
                // Entrée dans le motif : on applique le modèle s'il est seul.
                let birth = self.selected_patient().map(|p| p.birth_date);
                let only = match self
                    .editor
                    .as_ref()
                    .map(|e| e.suggestions(&self.templates, birth))
                {
                    Some(found) if found.len() == 1 => Some(found[0].template_id),
                    _ => None,
                };
                if let Some(id) = only {
                    self.apply_template(id);
                }
            }
            Message::Editor(EditorMessage::Close) => {
                let in_progress = self
                    .editor
                    .as_ref()
                    .is_some_and(|e| !e.consultation().is_closed());
                if in_progress && let Some(p) = self.practitioner() {
                    self.closing = Some(ClosingForm::new(ClosingMode::Closing, &p.profile, ""));
                }
            }
            Message::Editor(message) => {
                // Fin de l'édition : on enregistre tout de suite.
                let save_now = matches!(message, EditorMessage::EndEdit);
                // L'alerte de drapeau rouge : on amène aussi la carte à l'écran.
                let reveal = matches!(message, EditorMessage::RevealRedFlags);
                if let Some(editor) = &mut self.editor {
                    editor.update(message);
                }
                if save_now {
                    self.save_editor();
                }
                if reveal {
                    return ui::scroll_into_view::reveal(
                        ui::patient_view::PAGE_ID,
                        ui::flags_card::CARD_ID,
                    );
                }
            }
            Message::Autosave => self.save_editor(),

            Message::Billing(message) => return self.update_billing(message),
            Message::Profile(message) => return self.update_profile(message),
            Message::Settings(message) => return self.update_settings(message),
            Message::Templates(message) => return self.update_templates(message),

            // `None` : l'utilisateur a fermé le dialogue sans choisir.
            Message::ExportTo(None)
            | Message::RestoreChosen(None)
            | Message::BackupDirChosen(None)
            | Message::ImageChosen(_, None) => {}
            Message::ExportTo(Some(mut path)) => {
                if path.extension().is_none() {
                    path.set_extension(backup::EXTENSION);
                }
                match self.db.backup_to(&path) {
                    Ok(()) => self.notify(format!("Sauvegarde exportée : {}", path.display())),
                    Err(e) => self.notify_error(format!("Export impossible : {e}")),
                }
            }
            Message::RestoreChosen(Some(path)) => match db::inspect_backup(&path) {
                Ok(info) => self.restore_candidate = Some((path, info)),
                Err(e) => self.notify_error(format!("Restauration impossible : {e}")),
            },
            Message::BackupDirChosen(Some(dir)) => {
                if let Some(form) = &mut self.settings_form {
                    form.set_backup_dir(dir.display().to_string());
                }
                // Un dossier choisi dans la boîte de dialogue est enregistré tout de suite.
                self.save_backup_settings();
            }
            Message::ImageChosen(slot, Some(path)) => match self.import_image(&path) {
                Ok(id) => self.set_image(slot, Some(id)),
                Err(e) => self.notify_error(format!("{} : {e}", slot.label())),
            },

            Message::Import(message) => return self.update_import(message),
            Message::ImportFolderChosen(None) => {}
            Message::ImportFolderChosen(Some(dir)) => {
                self.import = Some(ImportScreen::Analyzing(import::Source::LibreOsteo));
                // L'analyse (lecture de la base, des documents) se fait dans
                // un fil à part : l'interface reste disponible.
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(import::libreosteo::analyze(&dir).map(Arc::new));
                });
                return Task::perform(
                    async move {
                        rx.await
                            .unwrap_or_else(|_| Err("Analyse interrompue.".into()))
                    },
                    Message::ImportAnalyzed,
                );
            }
            Message::ImportAnalyzed(result) => self.import_analyzed(result),
            Message::ImportReportSaveTo(None) => {}
            Message::ImportReportSaveTo(Some(path)) => {
                if let Some(ImportScreen::Done(report)) = &self.import {
                    match std::fs::write(&path, report.to_text()) {
                        Ok(()) => {
                            self.notify(format!("Compte rendu enregistré : {}", path.display()))
                        }
                        Err(e) => self.notify_error(format!("Enregistrement impossible : {e}")),
                    }
                }
            }

            Message::InvoiceFilter(filter) => {
                self.invoice_selection.set_filter(filter);
                self.invoice_pager.page = 0;
            }
            Message::InvoicePeriodKind(kind) => {
                self.invoice_pager.page = 0;
                let today = Local::now().date_naive();
                let s = &mut self.invoice_selection;
                match kind {
                    PeriodKind::Month => {
                        s.period = InvoicePeriod::month(today);
                        self.calendar.open = false;
                    }
                    PeriodKind::Year => {
                        s.period = InvoicePeriod::year(today);
                        self.calendar.open = false;
                    }
                    // La période ne change qu'une fois les deux jours choisis.
                    PeriodKind::Custom => self.calendar.open_at(s.period.bounds().0),
                }
            }
            Message::InvoicePeriodShift(steps) => {
                let s = &mut self.invoice_selection;
                s.period = s.period.shift(steps);
                self.invoice_pager.page = 0;
            }
            Message::InvoicePeriodToday => {
                let today = Local::now().date_naive();
                let s = &mut self.invoice_selection;
                s.period = match s.period.kind {
                    PeriodKind::Year => InvoicePeriod::year(today),
                    _ => InvoicePeriod::month(today),
                };
                self.calendar.open = false;
                self.invoice_pager.page = 0;
            }
            Message::Calendar(message) => {
                if let Some((start, end)) = self.calendar.update(message) {
                    self.invoice_selection.period = InvoicePeriod::custom(start, end);
                    self.invoice_pager.page = 0;
                }
            }
            Message::CashedOnly(on) => {
                self.invoice_selection.set_cashed_only(on);
                self.invoice_pager.page = 0;
            }
            Message::ExportCsv { anonymized } => {
                if self
                    .invoice_selection
                    .apply(self.page_invoices())
                    .is_empty()
                {
                    self.notify("Aucune facture à exporter sur cette période.".into());
                    return Task::none();
                }
                let suffix = if anonymized { " anonymisé" } else { "" };
                let name = format!(
                    "Factures {}{suffix}.csv",
                    self.invoice_selection.period.file_stamp()
                );
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Exporter les factures")
                    .set_file_name(name)
                    .add_filter("Tableur (CSV)", &["csv"]);
                return Task::perform(dialog.save_file(), move |file| {
                    Message::CsvSaveTo(file.map(|f| f.path().to_path_buf()), anonymized)
                });
            }
            Message::CsvSaveTo(None, _) => {}
            Message::CsvSaveTo(Some(path), anonymized) => self.write_csv(path, anonymized),
            Message::OpenInvoicePdf(id) => self.open_invoice_pdf(id),
            Message::AskInvoicePayment(id) => {
                self.confirm_cancel = None;
                self.confirm_paid = Some(id);
            }
            Message::AbortInvoicePayment => self.confirm_paid = None,
            Message::MarkInvoicePaid(id, method) => {
                self.confirm_paid = None;
                let today = Local::now().date_naive();
                if let Err(e) = self.db.set_payment(id, method, Some(today)) {
                    self.notify_error(format!("Enregistrement du règlement impossible : {e}"));
                }
                self.reload_invoices();
            }
            Message::AskCancelInvoice(id) => {
                self.confirm_paid = None;
                self.confirm_cancel = Some(id);
            }
            Message::AbortCancelInvoice => self.confirm_cancel = None,
            Message::Pager(target, message) => match target {
                PagerTarget::Invoices => self.invoice_pager.update(message),
                PagerTarget::PatientInvoices => self.patient_invoice_pager.update(message),
            },
            Message::ConfirmCancelInvoice(id) => self.cancel_invoice(id),

            Message::LoadDemo => {
                if let Err(e) = self.db.insert_demo_patients() {
                    self.notify_error(format!("Chargement impossible : {e}"));
                }
                self.reload_patients();
                if let Some(id) = self.patients.first().and_then(|p| p.id) {
                    self.open_patient(id);
                }
            }
            Message::DismissToast(id) => self.toasts.dismiss(id, self.now),
            Message::ToastTick(now) => self.toasts.expire(now),
            Message::Frame(_) => {
                self.motion.finish_theme(self.now);
                self.toasts.purge(self.now);
            }
            Message::RailHover(page) => self.motion.rail_hover(page, self.now),
            Message::Escape => {
                self.user_menu_open = false;
                self.send_form = None;
                self.delete_form = None;
                self.admin_form = None;
                self.questionnaire_dialog = None;
                self.test_sheet = None;
            }
            Message::Admin(message) => self.update_admin(message),
            Message::InvoiceOwner(owner) => {
                self.invoice_owner = owner;
                self.confirm_cancel = None;
                self.confirm_paid = None;
                self.invoice_pager.page = 0;
                self.reload_invoices();
            }
            Message::DeletePatient(message) => self.update_delete(message),
            Message::OpenSendInvoice(id) => {
                self.open_send_invoice(id);
            }
            Message::SendForm(SendMessage::Close) => {
                self.send_form = None;
            }
            Message::SendForm(SendMessage::Send) => {
                return self.send_invoice();
            }
            Message::SendForm(SendMessage::Body(action)) => {
                if let Some(form) = &mut self.send_form {
                    form.update(SendMessage::Body(action));
                }
            }
            Message::SendForm(other) => {
                if let Some(form) = &mut self.send_form {
                    form.update(other);
                }
            }
            Message::InvoiceSent {
                invoice_id,
                recipient,
                result,
            } => self.invoice_sent(invoice_id, recipient, result),
            Message::MailTested(result) => self.mail_tested(result),
            Message::FocusNext => {
                return ui::focus::cycle(true);
            }
            Message::FocusPrevious => {
                return ui::focus::cycle(false);
            }
            Message::WindowResized(size) => {
                let before = self.layout();
                self.window_size = size;
                let after = self.layout();
                let rearranged = (before.sessions, before.fields, before.side_panel)
                    != (after.sessions, after.fields, after.side_panel);
                // Les champs déplacés par la nouvelle disposition sont
                // reconstruits par Iced, sans focus : on le rend au champ
                // de la consultation où l'on écrivait.
                if rearranged
                    && self.page == Page::Patients
                    && self.tab == Tab::Consultations
                    && self.form.is_none()
                    && !self.patient_list_requested
                    && let Some(field) = self.editor.as_ref().and_then(|e| e.last_field)
                {
                    return iced::widget::operation::focus(ui::consultation_editor::field_id(
                        field,
                    ));
                }
            }
            Message::MonitorSize(id, Some(screen)) => {
                // Taille retenue sur un écran plus grand (écran externe
                // débranché) : on la ramène à 90 % de l'écran actuel.
                let size = self.window_size;
                if size.width > screen.width || size.height > screen.height {
                    let fitted = iced::Size::new(
                        size.width.min(screen.width * 0.9),
                        size.height.min(screen.height * 0.9),
                    );
                    self.window_size = fitted;
                    return iced::window::resize(id, fitted);
                }
            }
            Message::MonitorSize(_, None) => {}
            Message::Quit { maximized } => {
                let size = self.window_size;
                self.window_state
                    .remember(size.width, size.height, maximized);
                if let Err(e) = self.window_state.save(&self.dirs.window_state) {
                    // Plus d'interface pour l'afficher : on l'écrit dans le terminal.
                    eprintln!("Impossible de retenir la taille de la fenêtre : {e}");
                }
                // La base redevient un fichier unique (sans `-wal` ni `-shm`) :
                // `iced::exit` ne garantit pas que `Db` soit détruite proprement.
                if let Err(e) = self.db.close_cleanly() {
                    eprintln!("Fermeture de la base incomplète : {e}");
                }
                return iced::exit();
            }
            Message::CloseRequested => {
                // Dernière chance d'enregistrer avant de quitter.
                self.close_editor();
                // Sauvegarde de fin de séance, si quelque chose a changé.
                if self.db.total_changes() > self.changes_at_backup
                    && let Err(e) = self.auto_backup()
                {
                    // Plus d'interface pour l'afficher : on l'écrit dans le terminal.
                    eprintln!("Sauvegarde de fermeture impossible : {e}");
                }
                // Reste à noter la taille de la fenêtre : il faut d'abord
                // savoir si elle est maximisée (une tâche), puis `Quit`.
                return iced::window::latest().then(|id| match id {
                    Some(id) => {
                        iced::window::is_maximized(id).map(|maximized| Message::Quit { maximized })
                    }
                    None => Task::done(Message::Quit { maximized: false }),
                });
            }
        }
        Task::none()
    }

    // ───────────────────── Démarrage, connexion, session ─────────────────────

    fn reload_people(&mut self) {
        match (self.db.practitioners(), self.db.cabinets()) {
            (Ok(practitioners), Ok(cabinets)) => {
                self.practitioner_names = practitioners
                    .iter()
                    .filter_map(|p| Some((p.id?, p.short_name())))
                    .collect();
                self.practitioners = practitioners;
                self.cabinets = cabinets;
                // La session suit : statut d'administrateur, cabinet modifié…
                if let Some(session) = &mut self.session {
                    let id = session.practitioner.id;
                    if let Some(p) = self.practitioners.iter().find(|p| p.id == id) {
                        session.practitioner = p.clone();
                    }
                    let cabinet = session.cabinet.as_ref().and_then(|c| c.id);
                    if let Some(c) = self.cabinets.iter().find(|c| c.id == cabinet) {
                        session.cabinet = Some(c.clone());
                    }
                }
            }
            (Err(e), _) | (_, Err(e)) => {
                self.notify_error(format!("Lecture des praticiens impossible : {e}"))
            }
        }
    }

    /// Lit, sans figer la fenêtre, le secret du praticien présélectionné.
    /// Seulement au démarrage : « Verrouiller » ne la relance jamais.
    fn auto_unlock_task(&self) -> Task<Message> {
        let Screen::Login(LoginForm {
            selected: Some(id), ..
        }) = &self.screen
        else {
            return Task::none();
        };
        let (id, key, store) = (*id, self.login_key(*id), self.login_secrets.clone());
        Task::perform(async move { store.get(&key) }, move |read| {
            Message::AutoUnlockRead(id, read)
        })
    }

    /// Le secret lu au démarrage : connexion directe s'il est valide et que
    /// le praticien n'a rien commencé à taper entre-temps.
    fn auto_unlock(
        &mut self,
        id: i64,
        read: Result<Option<String>, mail::secrets::SecretError>,
    ) -> Task<Message> {
        // Seulement si l'on attend encore cette lecture (pas « Saisir mon mot
        // de passe » entre-temps) ; dans tous les autres cas, l'écran de
        // connexion revient, curseur dans le mot de passe.
        let waited = std::mem::take(&mut self.unlocking);
        let still_waiting = waited
            && matches!(
                &self.screen,
                Screen::Login(form) if form.selected == Some(id) && form.password.is_empty()
            );
        if !still_waiting {
            return Task::none();
        }
        let active = self
            .practitioners
            .iter()
            .any(|p| p.id == Some(id) && p.is_active() && p.has_password);
        let notice = match read {
            Ok(None) => return self.focus_login(),
            Err(_) => {
                "Déverrouillage automatique impossible : le trousseau de l'ordinateur n'est pas disponible."
            }
            Ok(Some(_)) if !active => {
                let _ = self.login_secrets.delete(&self.login_key(id));
                return self.focus_login();
            }
            Ok(Some(password)) => match self.db.check_password(id, &password) {
                Ok(true) => {
                    let cabinet = self.default_cabinet_for(id);
                    self.reload_people();
                    self.start_session(id, cabinet);
                    return Task::none();
                }
                Ok(false) => {
                    // Mot de passe changé depuis (ailleurs) : on oublie le secret.
                    let _ = self.login_secrets.delete(&self.login_key(id));
                    "Déverrouillage automatique impossible : le mot de passe a changé depuis. Réactivez-le dans votre profil."
                }
                Err(_) => {
                    "Déverrouillage automatique impossible : vérification du mot de passe en échec."
                }
            },
        };
        if let Screen::Login(form) = &mut self.screen {
            form.notice = Some(notice.into());
        }
        self.focus_login()
    }

    /// Le curseur dans le champ mot de passe de l'écran de connexion.
    fn focus_login(&self) -> Task<Message> {
        iced::widget::operation::focus(ui::auth::LOGIN_PASSWORD_ID)
    }

    /// La clé du trousseau de connexion d'un praticien, dans cette base.
    fn login_key(&self, practitioner_id: i64) -> String {
        format!("{}#{practitioner_id}", self.db_key)
    }

    /// Affiche l'écran de connexion (ou de premier démarrage s'il n'y a
    /// encore aucun praticien), en présélectionnant le dernier connecté.
    fn show_login(&mut self) {
        if self.practitioners.is_empty() {
            self.screen = Screen::Setup(SetupForm::default());
            return;
        }
        // Seuls les praticiens actifs se connectent.
        let active: Vec<i64> = self
            .practitioners
            .iter()
            .filter(|p| p.is_active())
            .filter_map(|p| p.id)
            .collect();
        let selected = self
            .settings
            .last_practitioner
            .filter(|id| active.contains(id))
            // Un seul praticien : inutile de le faire choisir.
            .or_else(|| (active.len() == 1).then(|| active[0]));
        let cabinet = selected.and_then(|id| self.default_cabinet_for(id));
        if let Some(p) =
            selected.and_then(|id| self.practitioners.iter().find(|p| p.id == Some(id)))
        {
            self.set_theme(Look::from_profile(&p.profile));
        }
        self.screen = Screen::Login(LoginForm::new(selected, cabinet));
    }

    /// Le cabinet proposé à la connexion : celui par défaut du praticien,
    /// sinon le premier.
    fn default_cabinet_for(&self, practitioner_id: i64) -> Option<i64> {
        let preferred = self
            .practitioners
            .iter()
            .find(|p| p.id == Some(practitioner_id))
            .and_then(|p| p.profile.default_cabinet)
            .filter(|id| self.active_cabinets().any(|c| c.id == Some(*id)));
        preferred.or_else(|| self.active_cabinets().next().and_then(|c| c.id))
    }

    fn update_auth(&mut self, message: AuthMessage) {
        match (&mut self.screen, message) {
            (Screen::Setup(form), AuthMessage::SetupChanged(field, value)) => {
                form.set(field, value)
            }
            (Screen::Setup(_), AuthMessage::SetupSubmit) => self.finish_setup(),
            (Screen::Login(_), AuthMessage::LoginSelect(id)) => {
                let cabinet = self.default_cabinet_for(id);
                if let Some(p) = self.practitioners.iter().find(|p| p.id == Some(id)) {
                    // Aperçu de son thème dès qu'on choisit son nom.
                    self.set_theme(Look::from_profile(&p.profile));
                }
                self.screen = Screen::Login(LoginForm::new(Some(id), cabinet));
            }
            (Screen::Login(form), AuthMessage::LoginPassword(value)) => {
                form.password = value;
                form.notice = None;
            }
            (Screen::Login(form), AuthMessage::LoginConfirm(value)) => form.confirm = value,
            (Screen::Login(form), AuthMessage::LoginCabinet(choice)) => {
                form.cabinet = Some(choice.id)
            }
            (Screen::Login(_), AuthMessage::LoginSubmit) => self.login(),
            _ => {} // message d'un autre écran : ignoré
        }
    }

    /// Premier démarrage : crée le praticien, son cabinet, et le connecte.
    fn finish_setup(&mut self) {
        let Screen::Setup(form) = &mut self.screen else {
            return;
        };
        let result = match form.validate() {
            Ok(result) => result,
            Err(message) => {
                form.error = Some(message);
                return;
            }
        };
        let created = (|| -> db::Result<(i64, i64)> {
            let practitioner_id = self
                .db
                .insert_practitioner(&result.practitioner, &result.password)?;
            let cabinet_id = self.db.insert_cabinet(&result.cabinet)?;
            self.db
                .set_membership(practitioner_id, cabinet_id, &result.siret)?;
            let mut practitioner = self.db.practitioner(practitioner_id)?;
            practitioner.profile.default_cabinet = Some(cabinet_id);
            self.db.update_practitioner(&practitioner)?;
            Ok((practitioner_id, cabinet_id))
        })();
        match created {
            Ok((practitioner_id, cabinet_id)) => {
                self.reload_people();
                self.start_session(practitioner_id, Some(cabinet_id));
            }
            Err(e) => {
                if let Screen::Setup(form) = &mut self.screen {
                    form.error = Some(format!("Création impossible : {e}"));
                }
            }
        }
    }

    fn login(&mut self) {
        let has_cabinets = self.active_cabinets().next().is_some();
        let Screen::Login(form) = &mut self.screen else {
            return;
        };
        let Some(id) = form.selected else { return };
        let Some(practitioner) = self
            .practitioners
            .iter()
            .find(|p| p.id == Some(id) && p.is_active())
        else {
            form.error = Some("Ce praticien n'a plus accès à Osteo.".into());
            return;
        };
        if has_cabinets && form.cabinet.is_none() {
            form.error = Some("Choisissez le cabinet où vous travaillez.".into());
            return;
        }

        if practitioner.has_password {
            match self.db.check_password(id, &form.password) {
                Ok(true) => {}
                Ok(false) => {
                    form.error = Some("Mot de passe incorrect.".into());
                    form.password.clear();
                    return;
                }
                Err(e) => {
                    form.error = Some(format!("Vérification impossible : {e}"));
                    return;
                }
            }
        } else {
            // Praticien repris d'une ancienne version : il choisit son mot de passe.
            if let Err(message) = crate::auth::validate_new(&form.password, &form.confirm) {
                form.error = Some(message);
                return;
            }
            if let Err(e) = self.db.set_password(id, &form.password) {
                form.error = Some(format!("Enregistrement du mot de passe impossible : {e}"));
                return;
            }
        }
        let cabinet = form.cabinet;
        self.reload_people();
        self.start_session(id, cabinet);
    }

    /// Ouvre la session d'un praticien authentifié.
    fn start_session(&mut self, practitioner_id: i64, cabinet_id: Option<i64>) {
        let practitioner = match self.db.practitioner(practitioner_id) {
            Ok(p) => p,
            Err(e) => {
                self.notify_error(format!("Lecture du praticien impossible : {e}"));
                return;
            }
        };
        self.set_theme(Look::from_profile(&practitioner.profile));
        self.session = Some(Session {
            practitioner,
            cabinet: None,
        });
        if let Some(cabinet_id) = cabinet_id {
            self.enter_cabinet(cabinet_id);
        }

        self.settings.last_practitioner = Some(practitioner_id);
        if let Err(e) = self.db.save_settings(&self.settings) {
            self.notify_error(format!("Enregistrement des paramètres impossible : {e}"));
        }

        self.screen = Screen::Main;
        // On arrive sur le tableau de bord : le résumé de l'activité.
        self.page = Page::Dashboard;
        self.user_menu_open = false;
        self.profile_form = None;
        self.settings_form = None;
        self.templates_form = None;
        self.reload_invoices();
        self.reload_templates();
        self.dashboard = Dashboard::new(Local::now().date_naive());
        self.refresh_dashboard();
        self.refresh_image_previews();
        // Aucun dossier ouvert : « Patients » mène à la recherche.
        self.selected = None;
    }

    /// Relit les modèles de consultation du praticien connecté (après lui
    /// avoir fourni les modèles d'exemple s'il ne les a jamais reçus).
    fn reload_templates(&mut self) {
        let Some(practitioner_id) = self.practitioner_id() else {
            self.templates.clear();
            return;
        };
        if let Err(e) = self.db.seed_example_templates(practitioner_id) {
            self.notify_error(format!("Création des modèles d'exemple impossible : {e}"));
        }
        match self.db.templates_of(practitioner_id) {
            Ok(templates) => self.templates = templates,
            Err(e) => self.notify_error(format!("Lecture des modèles impossible : {e}")),
        }
    }

    /// Le praticien connecté travaille désormais dans ce cabinet. S'il n'y
    /// avait jamais travaillé, le lien est créé (avec un SIRET à compléter).
    fn enter_cabinet(&mut self, cabinet_id: i64) {
        // Un cabinet supprimé n'est plus proposé : on n'y entre plus.
        let Some(cabinet) = self
            .cabinets
            .iter()
            .find(|c| c.id == Some(cabinet_id) && c.is_active())
            .cloned()
        else {
            return;
        };
        let Some(practitioner_id) = self.session.as_ref().and_then(|s| s.practitioner.id) else {
            return;
        };
        if self.siret_for(practitioner_id, cabinet_id).is_none()
            && let Err(e) = self.db.set_membership(practitioner_id, cabinet_id, "")
        {
            self.notify_error(format!("Enregistrement impossible : {e}"));
        }
        if let Some(session) = &mut self.session {
            session.cabinet = Some(cabinet);
        }
    }

    /// Affiche une information, qui disparaîtra seule après quelques secondes.
    fn notify(&mut self, text: String) {
        self.toasts.push(ToastKind::Info, text, Instant::now());
    }

    /// Affiche une erreur, qui reste jusqu'à ce qu'on la ferme.
    fn notify_error(&mut self, text: String) {
        self.toasts.push(ToastKind::Error, text, Instant::now());
    }

    fn switch_cabinet(&mut self, cabinet_id: i64) {
        self.save_editor();
        self.user_menu_open = false;
        self.enter_cabinet(cabinet_id);
        if let Some(cabinet) = self.session.as_ref().and_then(|s| s.cabinet.as_ref()) {
            self.notify(format!(
                "Vous travaillez maintenant au cabinet « {} ».",
                cabinet.display_name()
            ));
        }
    }

    /// Verrouille : retour à l'écran de connexion (rien n'est perdu, tout
    /// est enregistré avant).
    fn lock(&mut self) {
        self.close_editor();
        // Le praticien suivant ne voit pas les patients du précédent.
        self.recent.clear();
        self.selected = None;
        self.highlighted = None;
        self.form = None;
        self.history_form = None;
        self.document_form = None;
        self.confirm_delete_document = None;
        self.profile_form = None;
        self.settings_form = None;
        self.templates_form = None;
        self.closing = None;
        self.import = None;
        self.send_form = None;
        self.delete_form = None;
        self.admin_form = None;
        self.invoice_owner = None;
        self.owner_invoices.clear();
        self.retired_owners.clear();
        self.confirm_cancel = None;
        self.confirm_paid = None;
        // La taille de page est gardée, la page revient à 1.
        self.invoice_pager.page = 0;
        self.patient_invoice_pager.page = 0;
        self.session = None;
        self.invoices.clear();
        self.templates.clear();
        self.user_menu_open = false;
        self.patient_list_requested = false;
        self.toasts.clear();
        self.reload_people();
        self.show_login();
    }

    fn practitioner(&self) -> Option<&Practitioner> {
        self.session.as_ref().map(|s| &s.practitioner)
    }

    fn practitioner_id(&self) -> Option<i64> {
        self.practitioner().and_then(|p| p.id)
    }

    /// Le praticien connecté est-il administrateur ?
    fn is_admin(&self) -> bool {
        self.practitioner()
            .is_some_and(|p| p.is_admin && p.is_active())
    }

    /// Les cabinets encore proposés (connexion, changement de cabinet).
    fn active_cabinets(&self) -> impl Iterator<Item = &Cabinet> {
        self.cabinets.iter().filter(|c| c.is_active())
    }

    /// Le praticien connecté peut-il agir sur cette facture ? Oui si elle est
    /// à lui ; et, pour un administrateur, si elle est à un praticien retiré.
    fn may_manage_invoice(&self, id: i64) -> bool {
        let Some(owner) = self.invoice(id).map(|i| i.practitioner_id) else {
            return false;
        };
        Some(owner) == self.practitioner_id()
            || (self.is_admin()
                && self
                    .practitioners
                    .iter()
                    .any(|p| p.id == Some(owner) && !p.is_active()))
    }

    /// Pourquoi ce message est refusé au praticien connecté, s'il l'est.
    /// C'est le seul verrou des droits : chaque nouveau message réservé doit
    /// passer par ici (et `SettingsMessage::requires_admin`).
    fn refusal(&self, message: &Message) -> Option<&'static str> {
        const RESERVED: &str = "Réservé à l'administrateur.";
        const NOT_YOURS: &str = "Cette facture n'est pas la vôtre.";
        let reserved = match message {
            Message::Settings(m) => m.requires_admin(),
            Message::Admin(AdminMessage::Abort) => false,
            Message::Admin(_) => true,
            Message::ExportTo(Some(_))
            | Message::RestoreChosen(Some(_))
            | Message::BackupDirChosen(Some(_))
            | Message::Import(_)
            | Message::ImportFolderChosen(Some(_))
            | Message::ImportAnalyzed(_)
            | Message::ImportReportSaveTo(Some(_)) => true,
            Message::InvoiceOwner(Some(owner)) => {
                // Seulement un praticien retiré.
                return (!self.is_admin()
                    || !self
                        .practitioners
                        .iter()
                        .any(|p| p.id == Some(*owner) && !p.is_active()))
                .then_some(RESERVED);
            }
            Message::OpenInvoicePdf(id)
            | Message::AskInvoicePayment(id)
            | Message::MarkInvoicePaid(id, _)
            | Message::AskCancelInvoice(id)
            | Message::ConfirmCancelInvoice(id) => {
                return (!self.may_manage_invoice(*id)).then_some(NOT_YOURS);
            }
            // L'envoi passe par la messagerie du praticien connecté : ses
            // factures seulement.
            Message::OpenSendInvoice(id) => {
                let mine = self
                    .invoice(*id)
                    .is_some_and(|i| Some(i.practitioner_id) == self.practitioner_id());
                return (!mine).then_some(NOT_YOURS);
            }
            _ => false,
        };
        (reserved && !self.is_admin()).then_some(RESERVED)
    }

    /// Le SIRET d'un praticien dans un cabinet (`None` s'il n'y exerce pas).
    fn siret_for(&self, practitioner_id: i64, cabinet_id: i64) -> Option<String> {
        self.db
            .memberships_of(practitioner_id)
            .ok()?
            .into_iter()
            .find(|m| m.cabinet_id == cabinet_id)
            .map(|m| m.siret)
    }

    /// L'émetteur d'une facture pour une consultation : le praticien connecté,
    /// dans le cabinet où a eu lieu la séance (à défaut, le cabinet actuel).
    fn issuer_for(&self, consultation: Option<&Consultation>) -> Option<(Issuer, Option<i64>)> {
        let session = self.session.as_ref()?;
        let cabinet = consultation
            .and_then(|c| c.cabinet_id)
            .and_then(|id| self.cabinets.iter().find(|c| c.id == Some(id)))
            .or(session.cabinet.as_ref())
            .cloned()
            .unwrap_or_default();
        let siret = match (session.practitioner.id, cabinet.id) {
            (Some(p), Some(c)) => self.siret_for(p, c).unwrap_or_default(),
            _ => String::new(),
        };
        Some((
            Issuer::new(&session.practitioner, &cabinet, &siret),
            cabinet.id,
        ))
    }

    /// Modifie le profil du praticien connecté et l'enregistre.
    fn change_profile(&mut self, change: impl FnOnce(&mut Profile)) {
        let Some(session) = &mut self.session else {
            return;
        };
        change(&mut session.practitioner.profile);
        if let Err(e) = self.db.update_practitioner(&session.practitioner) {
            self.notify_error(format!("Enregistrement impossible : {e}"));
        }
        self.reload_people();
    }

    // ───────────────────────── Patients ─────────────────────────

    fn open_patient(&mut self, id: i64) {
        self.close_editor();
        self.history_form = None;
        self.document_form = None;
        self.confirm_delete_document = None;
        self.confirm_cancel = None;
        self.confirm_paid = None;
        // Nouveau patient : sa liste de factures repart de la page 1.
        self.patient_invoice_pager.page = 0;
        self.selected = Some(id);
        // En tête des récents, sans doublon.
        self.recent.retain(|&r| r != id);
        self.recent.insert(0, id);
        self.recent.truncate(RECENT_MAX);
        self.reload_documents();
        self.consultations = self.db.consultations_of(id).unwrap_or_else(|e| {
            self.notify_error(format!("Lecture des consultations impossible : {e}"));
            Vec::new()
        });
        // On rouvre la consultation la plus récente, s'il y en a une.
        if let Some(latest) = self.consultations.first() {
            self.editor = Some(ConsultationEditor::open(latest.clone()));
            self.load_questionnaires();
        }
    }

    /// Valide le formulaire, puis crée ou met à jour le patient en base.
    fn save_form(&mut self) {
        let Some(form) = &mut self.form else { return };

        let patient = match form.validate() {
            Ok(patient) => patient,
            Err(message) => {
                form.error = Some(message);
                return;
            }
        };

        // `match` sur un `Option<i64>` : nouveau patient ou modification ?
        let result = match patient.id {
            None => self.db.insert_patient(&patient),
            Some(id) => self.db.update_patient(&patient).map(|()| id),
        };

        match result {
            Ok(id) => {
                let is_new = patient.id.is_none();
                self.form = None;
                self.refresh_patient(id);
                if is_new {
                    self.open_patient(id);
                    self.tab = Tab::Informations;
                }
            }
            Err(e) => form.error = Some(format!("Enregistrement impossible : {e}")),
        }
    }

    fn save_history(&mut self) {
        let Some(form) = &self.history_form else {
            return;
        };
        let patient = form.patient();
        match self.db.update_patient(&patient) {
            Ok(()) => {
                self.history_form = None;
                if let Some(id) = patient.id {
                    self.refresh_patient(id);
                }
            }
            Err(e) => self.notify_error(format!("Enregistrement des antécédents impossible : {e}")),
        }
    }

    // ───────────────────────── Documents ─────────────────────────

    fn reload_documents(&mut self) {
        let Some(patient_id) = self.selected else {
            self.documents.clear();
            return;
        };
        self.documents = self.db.documents(patient_id).unwrap_or_else(|e| {
            self.notify_error(format!("Lecture des documents impossible : {e}"));
            Vec::new()
        });
    }

    /// Valide le formulaire, puis ajoute ou modifie le document.
    fn save_document(&mut self) {
        let Some(patient_id) = self.selected else {
            return;
        };
        let added_by = self.practitioner_id();
        let Some(form) = &mut self.document_form else {
            return;
        };
        let fields = match form.validate() {
            Ok(fields) => fields,
            Err(message) => {
                form.error = Some(message);
                return;
            }
        };
        // `self.db` et `self.document_form` sont deux champs distincts :
        // Rust accepte qu'on emprunte l'un pendant qu'on modifie l'autre.
        let result = match (form.document_id(), form.file()) {
            (Some(id), _) => self.db.update_document(id, &fields),
            (None, Some(file)) => self
                .db
                .insert_document(patient_id, &fields, file, added_by)
                .map(|_| ()),
            (None, None) => return,
        };
        match result {
            Ok(()) => {
                self.document_form = None;
                self.reload_documents();
            }
            Err(e) => form.error = Some(format!("Enregistrement impossible : {e}")),
        }
    }

    /// Écrit une copie du document sur le disque et l'ouvre avec
    /// l'application habituelle du système.
    fn open_document(&mut self, id: i64) {
        match self.write_document_copy(id) {
            Ok(path) => {
                if let Err(e) = open::that_detached(&path) {
                    self.notify_error(format!("Impossible d'ouvrir {} : {e}", path.display()));
                }
            }
            Err(e) => self.notify_error(format!("Impossible d'ouvrir le document : {e}")),
        }
    }

    /// La copie à ouvrir, dans `Dirs::documents` (séparée de l'ouverture
    /// pour que les tests ne lancent aucune application).
    fn write_document_copy(&self, id: i64) -> Result<PathBuf, String> {
        let doc = self
            .documents
            .iter()
            .find(|d| d.id == id)
            .ok_or("document introuvable")?;
        let file = self.db.document_data(id).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.dirs.documents).map_err(|e| e.to_string())?;
        let path = self.dirs.documents.join(document::file_name(doc));
        std::fs::write(&path, &file.data).map_err(|e| e.to_string())?;
        Ok(path)
    }

    // ───────────────────────── Administration ─────────────────────────

    /// Les actions d'administration. Le droit (administrateur) est déjà
    /// vérifié par `refusal` avant d'arriver ici.
    fn update_admin(&mut self, message: AdminMessage) {
        let Some(me) = self.practitioner_id() else {
            return;
        };
        let current_cabinet = self
            .session
            .as_ref()
            .and_then(|s| s.cabinet.as_ref())
            .and_then(|c| c.id);
        match message {
            AdminMessage::ToggleAdmin(id, admin) => match self.db.set_admin(id, admin) {
                Ok(()) => self.after_admin_change(),
                Err(e) => self.notify_error(db::describe(&e, "Changement impossible")),
            },
            AdminMessage::AskRetire(id) => {
                if id == me {
                    self.notify_error(db::Refusal::SelfRetirement.message().into());
                    return;
                }
                match self.db.retirement_summary(id) {
                    Ok(summary) => {
                        self.admin_form = Some(AdminForm::Retire {
                            id,
                            summary,
                            error: None,
                        })
                    }
                    Err(e) => self.notify_error(format!("Lecture du praticien impossible : {e}")),
                }
            }
            AdminMessage::Reinstate(id) => match self.db.reinstate_practitioner(id) {
                Ok(()) => {
                    self.after_admin_change();
                    let name = self
                        .practitioner_names
                        .get(&id)
                        .cloned()
                        .unwrap_or_default();
                    self.notify(format!("{name} peut de nouveau se connecter."));
                }
                Err(e) => self.notify_error(format!("Réintégration impossible : {e}")),
            },
            AdminMessage::AskDeleteCabinet(id) => {
                if Some(id) == current_cabinet {
                    self.notify_error(db::Refusal::CabinetInUse.message().into());
                    return;
                }
                if !self.active_cabinets().any(|c| c.id != Some(id)) {
                    self.notify_error(db::Refusal::LastCabinet.message().into());
                    return;
                }
                match self.db.cabinet_summary(id) {
                    Ok(summary) => {
                        self.admin_form = Some(AdminForm::DeleteCabinet {
                            id,
                            summary,
                            error: None,
                        })
                    }
                    Err(e) => self.notify_error(format!("Lecture du cabinet impossible : {e}")),
                }
            }
            AdminMessage::RestoreCabinet(id) => match self.db.restore_cabinet(id) {
                Ok(()) => {
                    self.after_admin_change();
                    self.notify("Cabinet rétabli.".into());
                }
                Err(e) => self.notify_error(format!("Rétablissement impossible : {e}")),
            },
            AdminMessage::Abort => self.admin_form = None,
            AdminMessage::Confirm => self.confirm_admin(me, current_cabinet),
        }
    }

    /// Exécute l'action de la fenêtre de confirmation : copie de sécurité
    /// d'abord (sans elle, rien n'est modifié), puis l'action.
    fn confirm_admin(&mut self, me: i64, current_cabinet: Option<i64>) {
        let Some(form) = &self.admin_form else {
            return;
        };
        let target = match form {
            AdminForm::Retire { id, .. } => Ok(*id),
            AdminForm::DeleteCabinet { id, .. } => Err(*id),
        };
        if target == Err(current_cabinet.unwrap_or(-1)) {
            self.set_admin_error(db::Refusal::CabinetInUse.message().into());
            return;
        }

        let dir = self.backup_dir();
        let safety = dir.join(backup::pre_admin_file_name(Local::now().naive_local()));
        if let Err(e) = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| self.db.backup_to(&safety).map_err(|e| e.to_string()))
        {
            self.set_admin_error(format!(
                "Rien n'a été modifié : la sauvegarde de sécurité a échoué ({e})"
            ));
            return;
        }

        let now = Local::now().naive_local();
        let notice = match target {
            Ok(id) => self.db.retire_practitioner(id, me, now).map(|()| {
                // Plus de connexion sans saisie pour lui sur cet ordinateur.
                let _ = self.login_secrets.delete(&self.login_key(id));
                let name = self
                    .practitioner_names
                    .get(&id)
                    .cloned()
                    .unwrap_or_default();
                format!("{name} n'a plus accès à Osteo. Ses données sont conservées.")
            }),
            Err(id) => self
                .db
                .delete_cabinet(id, now)
                .map(|removal| match removal {
                    db::CabinetRemoval::Erased => "Cabinet supprimé.".to_string(),
                    db::CabinetRemoval::Archived => {
                        "Cabinet supprimé. Ses consultations et factures le gardent.".to_string()
                    }
                }),
        };
        match notice {
            Ok(notice) => {
                self.admin_form = None;
                if let (Err(id), Some(form)) = (target, &mut self.settings_form)
                    && form.cabinet.as_ref().and_then(|e| e.draft.id) == Some(id)
                {
                    form.cabinet = None;
                }
                self.after_admin_change();
                self.notify(notice);
            }
            Err(e) => self.set_admin_error(db::describe(&e, "Action impossible")),
        }
    }

    fn set_admin_error(&mut self, message: String) {
        if let Some(form) = &mut self.admin_form {
            form.set_error(message);
        }
    }

    /// Après une action d'administration : on relit praticiens et cabinets
    /// (la session suit), puis les factures. Si le praticien connecté vient
    /// de perdre son statut, les fenêtres réservées ouvertes se ferment.
    fn after_admin_change(&mut self) {
        self.reload_people();
        self.reload_invoices();
        if !self.is_admin() {
            self.admin_form = None;
            self.restore_candidate = None;
            self.import = None;
            if let Some(form) = &mut self.settings_form
                && form.cabinet.as_ref().is_some_and(|e| e.draft.id.is_none())
            {
                form.cabinet = None;
            }
        }
    }

    // ─────────────────── Suppression d'un patient (RGPD) ───────────────────

    fn update_delete(&mut self, message: DeleteMessage) {
        match message {
            DeleteMessage::Open => {
                let Some(patient) = self.selected_patient() else {
                    return;
                };
                let (Some(id), family_name, display_name) = (
                    patient.id,
                    patient.family_name.clone(),
                    patient.display_name(),
                ) else {
                    return;
                };
                match self.db.deletion_summary(id) {
                    Ok(summary) => {
                        self.delete_form = Some(DeleteForm {
                            patient_id: id,
                            display_name,
                            family_name,
                            summary,
                            typed: String::new(),
                            error: None,
                        })
                    }
                    Err(e) => self.notify_error(format!("Lecture du dossier impossible : {e}")),
                }
            }
            DeleteMessage::Typed(typed) => {
                if let Some(form) = &mut self.delete_form {
                    form.typed = typed;
                }
            }
            DeleteMessage::Close => self.delete_form = None,
            DeleteMessage::Confirm => self.delete_patient(),
        }
    }

    /// Supprime le patient de la fenêtre de confirmation : copie de sécurité,
    /// puis suppression tout ou rien.
    fn delete_patient(&mut self) {
        let Some(form) = &self.delete_form else {
            return;
        };
        if !form.can_confirm() {
            return;
        }
        let id = form.patient_id;
        // On abandonne ce qui est ouvert sur ce patient, sans l'enregistrer :
        // ses données vont être effacées (exception voulue à la règle
        // « save_editor avant de quitter », voir specs/010, plan.md).
        if self.selected == Some(id) {
            self.editor = None;
            self.closing = None;
            self.history_form = None;
            self.document_form = None;
            self.confirm_delete_document = None;
            self.consultations.clear();
            self.documents.clear();
        }
        self.form = None;
        self.confirm_cancel = None;
        self.confirm_paid = None;

        // Copie de sécurité d'abord : sans elle, on ne supprime rien.
        let dir = self.backup_dir();
        let safety = dir.join(backup::pre_deletion_file_name(Local::now().naive_local()));
        if let Err(e) = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| self.db.backup_to(&safety).map_err(|e| e.to_string()))
        {
            if let Some(form) = &mut self.delete_form {
                form.error = Some(format!(
                    "Suppression annulée : la sauvegarde de sécurité a échoué ({e})"
                ));
            }
            return;
        }
        match self.db.delete_patient(id, Local::now().naive_local()) {
            Ok(kept) => {
                self.delete_form = None;
                self.forget_patient(id);
                self.reload_invoices();
                self.refresh_dashboard();
                if self.selected == Some(id) {
                    // Retour à la recherche plutôt qu'au premier patient venu.
                    self.close_editor();
                    self.selected = None;
                }
                self.notify(if kept > 0 {
                    "Patient supprimé. Ses factures sont conservées.".into()
                } else {
                    "Patient supprimé.".into()
                });
            }
            Err(e) => {
                if let Some(form) = &mut self.delete_form {
                    form.error = Some(format!("Suppression impossible : {e}"));
                }
            }
        }
    }

    fn reload_patients(&mut self) {
        match self.db.patients() {
            Ok(patients) => self.patients = patients,
            Err(e) => self.notify_error(format!("Lecture des patients impossible : {e}")),
        }
        self.reload_last_visits();
    }

    /// Remet à jour un seul patient dans la liste (après sa création ou sa
    /// modification), sans relire toute la patientèle : on relit sa fiche
    /// telle qu'enregistrée et on la range à sa place. Le résultat est le même
    /// qu'une relecture complète (même ordre que la base, voir `list_order`).
    fn refresh_patient(&mut self, id: i64) {
        self.patients.retain(|p| p.id != Some(id));
        match self.db.patient(id) {
            Ok(patient) => {
                let at = self
                    .patients
                    .binary_search_by(|p| list_order(p, &patient))
                    .unwrap_or_else(|at| at);
                self.patients.insert(at, patient);
            }
            // Lecture impossible : on se rabat sur la relecture complète.
            Err(_) => self.reload_patients(),
        }
    }

    /// Retire un patient supprimé de la liste et de tout ce qui s'y rapporte
    /// (dernières visites, nombre de séances, patients récents).
    fn forget_patient(&mut self, id: i64) {
        self.patients.retain(|p| p.id != Some(id));
        self.last_visits.remove(&id);
        self.consultation_counts.remove(&id);
        self.recent.retain(|&r| r != id);
    }

    fn reload_last_visits(&mut self) {
        if let Ok(visits) = self.db.last_visits() {
            self.last_visits = visits;
        }
        if let Ok(counts) = self.db.consultation_counts() {
            self.consultation_counts = counts;
        }
    }

    /// La recherche est-elle à l'écran (page Patients, aucun dossier ou
    /// « ‹ Patients ») ?
    /// Ouvre la fiche d'un test (lecture seule si la consultation l'est).
    fn open_test_sheet(&mut self, code: &str) {
        if let Some(editor) = &self.editor {
            self.test_sheet = TestSheet::open(code, editor.clinical(), editor.read_only());
        }
    }

    /// Une consultation est affichée (dossier, onglet Consultations).
    fn consultation_shown(&self) -> bool {
        self.page == Page::Patients
            && !self.search_shown()
            && self.form.is_none()
            && self.tab == Tab::Consultations
            && self.editor.is_some()
    }

    fn search_shown(&self) -> bool {
        (self.selected.is_none() && self.form.is_none()) || self.patient_list_requested
    }

    /// Le curseur dans la barre de recherche, son texte sélectionné (on
    /// retape par-dessus).
    fn focus_search(&self) -> Task<Message> {
        Task::batch([
            iced::widget::operation::focus(ui::patient_list::SEARCH_ID),
            iced::widget::operation::select_all(ui::patient_list::SEARCH_ID),
        ])
    }

    /// Monte ou descend la ligne mise en avant, et la garde visible.
    fn move_highlight(&mut self, step: i32) -> Task<Message> {
        let count = self.visible_patients().len();
        if count == 0 {
            self.highlighted = None;
            return Task::none();
        }
        let next = match self.highlighted {
            None => 0,
            Some(i) => (i as i64 + i64::from(step)).clamp(0, count as i64 - 1) as usize,
        };
        self.highlighted = Some(next);
        self.motion.search_highlight(next, self.now);
        match ui::patient_list::offset_to_show(next, self.patient_scroll, self.recent_shown()) {
            Some(y) => iced::widget::operation::scroll_to(
                ui::patient_list::LIST_ID,
                iced::widget::operation::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ),
            None => Task::none(),
        }
    }

    /// Les récents sont affichés : saisie vide, et au moins un patient.
    fn recent_shown(&self) -> bool {
        self.search.trim().is_empty() && !self.recent_patients().is_empty()
    }

    /// « Ouverts récemment » : les patients ouverts pendant la session, puis
    /// ceux des dernières consultations, 6 au plus.
    fn recent_patients(&self) -> Vec<&Patient> {
        let find = |id: i64| self.patients.iter().find(|p| p.id == Some(id));
        let mut out: Vec<&Patient> = self.recent.iter().filter_map(|&id| find(id)).collect();
        if out.len() < RECENT_MAX {
            let mut by_visit: Vec<(&i64, &NaiveDate)> = self.last_visits.iter().collect();
            // La plus récente d'abord ; à date égale, l'ordre des identifiants.
            by_visit.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            for (&id, _) in by_visit {
                if out.len() >= RECENT_MAX {
                    break;
                }
                if !out.iter().any(|p| p.id == Some(id))
                    && let Some(p) = find(id)
                {
                    out.push(p);
                }
            }
        }
        out
    }

    fn selected_patient(&self) -> Option<&Patient> {
        let id = self.selected?; // `?` sur une Option : renvoie None si vide.
        self.patients.iter().find(|p| p.id == Some(id))
    }

    // ─────────────────────── Consultations ───────────────────────

    fn new_consultation(&mut self) {
        let Some(patient_id) = self.selected else {
            return;
        };
        self.close_editor();

        let mut consultation = Consultation::new(patient_id);
        // Qui reçoit le patient, et où.
        consultation.practitioner_id = self.practitioner_id();
        consultation.cabinet_id = self
            .session
            .as_ref()
            .and_then(|s| s.cabinet.as_ref())
            .and_then(|c| c.id);
        // Le patient est déjà venu ? C'est a priori une séance de suivi.
        if !self.consultations.is_empty() {
            consultation.kind = Kind::Continuation;
        }

        // On crée la ligne en base tout de suite : l'enregistrement
        // automatique n'a plus ensuite qu'à la mettre à jour.
        match self.db.insert_consultation(&consultation) {
            Ok(id) => {
                consultation.id = Some(id);
                self.consultations.insert(0, consultation.clone());
                self.editor = Some(ConsultationEditor::open(consultation));
                self.load_questionnaires();
                self.reload_last_visits();
            }
            Err(e) => self.notify_error(format!("Création de la consultation impossible : {e}")),
        }
    }

    /// Change le thème d'un coup (démarrage, écran de connexion).
    fn set_theme(&mut self, theme: Look) {
        self.theme = theme;
        self.motion.reset();
    }

    /// Change le thème par un fondu des couleurs (choix dans « Mon profil »).
    /// Le fondu part des couleurs affichées à cet instant : changer encore de
    /// thème pendant un fondu repart de là, sans saut.
    fn set_theme_animated(&mut self, theme: Look) {
        let displayed = self.colors();
        self.theme = theme;
        self.motion.theme(displayed, theme, self.now);
    }

    fn open_consultation(&mut self, id: i64) {
        if let Some(c) = self.consultations.iter().find(|c| c.id == Some(id)) {
            self.editor = Some(ConsultationEditor::open(c.clone()));
            self.load_questionnaires();
        }
    }

    /// Charge les résultats de questionnaires de la consultation ouverte et
    /// les passations précédentes du patient.
    fn load_questionnaires(&mut self) {
        let Some((id, patient_id)) = self
            .editor
            .as_ref()
            .and_then(|e| Some((e.id()?, e.patient_id())))
        else {
            return;
        };
        let loaded = self.db.questionnaire_results_of(id).and_then(|results| {
            let previous = self.db.previous_questionnaire_results(patient_id, id)?;
            Ok((results, previous))
        });
        // Les tests notés aux séances précédentes (« la dernière fois »).
        if let Some(editor) = &mut self.editor {
            let date = editor.consultation().date;
            editor.previous_tests = crate::model::clinical::previous_results(
                self.consultations
                    .iter()
                    .filter(|c| c.id != Some(id))
                    .map(|c| (c.date, &c.clinical)),
                date,
            );
        }
        self.load_pain_context(id);
        match loaded {
            Ok((results, previous)) => {
                if let Some(editor) = &mut self.editor {
                    editor.set_questionnaires(results, previous);
                }
            }
            Err(e) => self.notify_error(format!("Lecture des questionnaires impossible : {e}")),
        }
    }

    /// Donne à la carte « Douleur » la séance précédente notée du patient,
    /// l'existence d'une séance antérieure et l'âge du patient à la date de
    /// la consultation ouverte (`id`).
    fn load_pain_context(&mut self, id: i64) {
        let birth = self.selected_patient().map(|p| p.birth_date);
        let Some(editor) = &mut self.editor else {
            return;
        };
        let date = editor.consultation().date;
        let others = || {
            self.consultations
                .iter()
                .filter(|c| c.id != Some(id) && c.date <= date)
        };
        let previous = crate::model::pain::previous(
            others().map(|c| (c.id, c.date, c.reason.as_str(), &c.pain)),
            Some(id),
            date,
        );
        let has_previous_session = others().next().is_some();
        let months = birth.and_then(|b| crate::model::patient::months_on(b, date.date()));
        editor.set_pain_context(previous, has_previous_session, months);
    }

    /// Un message de la fenêtre de saisie d'un questionnaire.
    fn update_questionnaire(&mut self, message: DialogMessage) {
        let Some(dialog) = &mut self.questionnaire_dialog else {
            return;
        };
        let questionnaire = dialog.questionnaire;
        match dialog.update(message) {
            DialogAction::None => {}
            DialogAction::Close => self.questionnaire_dialog = None,
            DialogAction::Save {
                mode,
                answers,
                outcome,
            } => {
                let Some(consultation_id) = self.editor.as_ref().and_then(|e| e.id()) else {
                    return;
                };
                let result = crate::model::questionnaire::QuestionnaireResult::new(
                    consultation_id,
                    questionnaire,
                    mode,
                    answers,
                    outcome,
                    Local::now()
                        .naive_local()
                        .with_nanosecond(0)
                        .unwrap_or_default(),
                );
                match self.db.save_questionnaire_result(&result) {
                    Ok(_) => {
                        self.questionnaire_dialog = None;
                        self.load_questionnaires();
                        self.notify(format!("{} : résultat enregistré", questionnaire.name));
                    }
                    // La fenêtre reste ouverte : rien n'est perdu.
                    Err(e) => {
                        self.notify_error(format!("Enregistrement du résultat impossible : {e}"))
                    }
                }
            }
        }
    }

    /// Applique à la consultation ouverte le modèle `id` du praticien.
    fn apply_template(&mut self, id: i64) {
        let Some(model) = self.templates.iter().find(|t| t.id == Some(id)) else {
            return;
        };
        if let Some(editor) = &mut self.editor {
            editor.apply_template(model);
        }
    }

    /// Enregistre la consultation ouverte si elle a été modifiée.
    fn save_editor(&mut self) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if !editor.dirty {
            return;
        }
        let consultation = editor.consultation();
        match self.db.update_consultation(&consultation) {
            Ok(()) => {
                editor.mark_saved();
                // On met à jour la copie affichée dans la chronologie.
                if let Some(slot) = self
                    .consultations
                    .iter_mut()
                    .find(|c| c.id == consultation.id)
                {
                    *slot = consultation;
                }
            }
            Err(e) => self.notify_error(format!(
                "Enregistrement de la consultation impossible : {e}"
            )),
        }
    }

    /// Enregistre puis ferme l'éditeur. Une consultation restée vide (ouverte
    /// par erreur) est supprimée pour ne pas encombrer l'historique.
    fn close_editor(&mut self) {
        self.closing = None;
        self.questionnaire_dialog = None;
        self.save_editor();
        let Some(editor) = self.editor.take() else {
            return;
        };
        let consultation = editor.consultation();
        // « let chains » (Rust 2024) : plusieurs conditions enchaînées avec
        // `&&`, dont un `let` qui extrait l'identifiant au passage.
        if let Some(id) = consultation.id
            && consultation.is_blank()
            && !editor.has_results()
            && !consultation.is_closed()
            && self.db.delete_consultation(id).is_ok()
        {
            self.consultations.retain(|c| c.id != Some(id));
            self.reload_last_visits();
        }
    }

    /// La consultation ouverte peut être supprimée : elle est en cours et
    /// aucune facture (même annulée) n'y renvoie. La base l'interdirait de
    /// toute façon (`ON DELETE RESTRICT`), on évite juste de proposer le bouton.
    fn consultation_deletable(&self) -> bool {
        let Some(editor) = &self.editor else {
            return false;
        };
        let consultation = editor.consultation();
        match consultation.id {
            Some(id) => {
                !consultation.is_closed()
                    && !self.invoices.iter().any(|i| i.consultation_id == Some(id))
            }
            None => false,
        }
    }

    /// Supprime la consultation ouverte, après confirmation dans l'éditeur.
    fn delete_open_consultation(&mut self) {
        if !self.consultation_deletable() {
            return;
        }
        let Some(id) = self.editor.as_ref().and_then(|e| e.id()) else {
            return;
        };
        match self.db.delete_consultation(id) {
            Ok(()) => {
                // On ferme sans enregistrer : la ligne n'existe plus.
                self.editor = None;
                self.closing = None;
                self.consultations.retain(|c| c.id != Some(id));
                self.reload_last_visits();
            }
            Err(e) => self.notify_error(format!("Suppression impossible : {e}")),
        }
    }

    // ───────────────────────── Facturation ─────────────────────────

    fn update_billing(&mut self, message: BillingMessage) -> Task<Message> {
        match message {
            BillingMessage::ReasonEdit(action) => {
                if let Some(form) = &mut self.closing {
                    form.update(BillingMessage::ReasonEdit(action), &[]);
                }
            }
            BillingMessage::Decide => {
                // Seulement pour une consultation clôturée sans facture en
                // vigueur : une facture émise ne se défait que par un avoir.
                let Some(consultation) = self.editor.as_ref().map(|e| e.consultation()) else {
                    return Task::none();
                };
                let invoiced = consultation
                    .id
                    .is_some_and(|id| self.active_invoice(id).is_some());
                if consultation.is_closed()
                    && !invoiced
                    && let Some(p) = self.practitioner()
                {
                    self.closing = Some(ClosingForm::new(
                        ClosingMode::Decide,
                        &p.profile,
                        &consultation.not_billed_reason,
                    ));
                }
            }
            BillingMessage::Abort => {
                self.closing = None;
            }
            BillingMessage::Confirm => match self.closing.as_ref().map(|f| f.choice) {
                Some(Choice::Billed) => self.issue_invoice(),
                Some(Choice::NotBilled) => self.confirm_not_billed(),
                None => {}
            },
            BillingMessage::OpenPdf(id) => self.open_invoice_pdf(id),
            BillingMessage::GoToSettings => {
                // Il manque une information du profil ? On ouvre le profil ;
                // sinon c'est le cabinet, dans les paramètres.
                let consultation = self.editor.as_ref().map(|e| e.consultation());
                let missing = self
                    .issuer_for(consultation.as_ref())
                    .map(|(i, _)| i.missing_for_invoicing());
                let profile =
                    missing.is_some_and(|m| m.iter().any(|item| item.contains("Mon profil")));
                return self.update(Message::Navigate(if profile {
                    Page::Profile
                } else {
                    Page::Settings
                }));
            }
            other => {
                let rates = self
                    .practitioner()
                    .map(|p| p.profile.rates.clone())
                    .unwrap_or_default();
                if let Some(form) = &mut self.closing {
                    form.update(other, &rates);
                }
            }
        }
        Task::none()
    }

    fn update_dashboard(&mut self, message: DashboardMessage) -> Task<Message> {
        let d = &mut self.dashboard;
        match message {
            DashboardMessage::Period(period) => {
                d.period = period;
                // Nouvelle vue : on regarde la période en cours.
                d.anchor = Local::now().date_naive();
                // Une date choisie pour un mois ne désigne pas une année :
                // on revient à la comparaison par défaut.
                // En vue Année, « période précédente » n'est pas proposée (elle
                // se confond avec « l'an dernier »).
                if d.comparison.is_custom()
                    || (period == stats::Period::Year
                        && d.comparison == stats::Comparison::Previous)
                {
                    d.comparison = stats::Comparison::default();
                }
            }
            DashboardMessage::Compare(comparison) => {
                d.comparison = match comparison {
                    // Premier choix « au choix » : la période d'avant, à
                    // affiner dans la liste.
                    stats::Comparison::Custom(_) if !d.comparison.is_custom() => {
                        stats::Comparison::Custom(d.period.shift(d.anchor, -1))
                    }
                    stats::Comparison::Custom(_) => d.comparison,
                    other => other,
                }
            }
            DashboardMessage::CompareTo(choice) => {
                d.comparison = stats::Comparison::Custom(choice.anchor);
            }
            DashboardMessage::Previous => d.anchor = d.period.shift(d.anchor, -1),
            DashboardMessage::Next => d.anchor = d.period.shift(d.anchor, 1),
            DashboardMessage::Today => d.anchor = Local::now().date_naive(),
            DashboardMessage::ShowUnpaid => {
                // Toutes les factures à encaisser, même anciennes : de la plus
                // ancienne jusqu'à aujourd'hui.
                let today = Local::now().date_naive();
                let oldest = self
                    .invoices
                    .iter()
                    .filter(|i| invoicing::is_unpaid(i))
                    .map(|i| i.date.date())
                    .min()
                    .unwrap_or(today);
                self.invoice_selection.period = InvoicePeriod::custom(oldest, today);
                self.invoice_selection.set_filter(Filter::Unpaid);
                self.invoice_pager.page = 0;
                // Le tableau de bord parle des factures du praticien connecté.
                self.invoice_owner = None;
                self.reload_invoices();
                return self.update(Message::Navigate(Page::Invoices));
            }
            DashboardMessage::Toggle(list) => {
                d.open = if d.open == Some(list) {
                    None
                } else {
                    Some(list)
                };
                return Task::none();
            }
            DashboardMessage::OpenConsultation {
                patient,
                consultation,
            } => {
                let _ = self.update(Message::Navigate(Page::Patients));
                let _ = self.update(Message::PatientSelected(patient));
                let _ = self.update(Message::TabSelected(Tab::Consultations));
                return self.update(Message::ConsultationSelected(consultation));
            }
        }
        self.recompute_dashboard();
        Task::none()
    }

    /// Relit les consultations du praticien, puis recalcule les chiffres.
    fn refresh_dashboard(&mut self) {
        let Some(me) = self.practitioner_id() else {
            return;
        };
        match self.db.visits_of(me) {
            Ok(visits) => self.visits = visits,
            Err(e) => self.notify_error(format!("Lecture des consultations impossible : {e}")),
        }
        self.recompute_dashboard();
    }

    fn recompute_dashboard(&mut self) {
        let d = &mut self.dashboard;
        let today = Local::now().date_naive();
        d.stats = stats::compute(
            d.period,
            d.anchor,
            today,
            stats::compare_anchor(d.period, d.anchor, d.comparison),
            &self.visits,
            &self.invoices,
            &self.patients,
            self.settings.imported_at,
        );
        let first = stats::first_activity(&self.visits, &self.invoices);
        d.choices = stats::comparable_periods(d.period, first, today, d.anchor);
    }

    /// Les factures du praticien connecté.
    fn reload_invoices(&mut self) {
        let Some(me) = self.practitioner_id() else {
            self.invoices.clear();
            return;
        };
        // Un administrateur peut afficher les factures d'un praticien retiré ;
        // si ce n'est plus possible (réintégré, statut perdu), on revient aux siennes.
        let owner = self.invoice_owner.filter(|owner| {
            self.is_admin()
                && self
                    .practitioners
                    .iter()
                    .any(|p| p.id == Some(*owner) && !p.is_active())
        });
        self.invoice_owner = owner;
        match self.db.invoices() {
            Ok(invoices) => {
                let owners = invoices.iter().map(|i| i.practitioner_id).collect();
                self.retired_owners = self.retired_with_invoices(&owners);
                let (mine, others): (Vec<Invoice>, Vec<Invoice>) =
                    invoices.into_iter().partition(|i| i.practitioner_id == me);
                self.invoices = mine;
                self.owner_invoices = match owner {
                    Some(owner) => others
                        .into_iter()
                        .filter(|i| i.practitioner_id == owner)
                        .collect(),
                    None => Vec::new(),
                };
            }
            Err(e) => self.notify_error(format!("Lecture des factures impossible : {e}")),
        }
        self.email_statuses = self.db.email_statuses(me).unwrap_or_default();
    }

    /// Les factures et avoirs du praticien connecté pour le patient ouvert,
    /// du plus récent au plus ancien. Un simple filtre sur `self.invoices`,
    /// rechargé après chaque action : l'onglet patient et la page « Factures »
    /// voient donc toujours le même état.
    fn patient_invoices(&self) -> Vec<&Invoice> {
        let Some(patient) = self.selected else {
            return Vec::new();
        };
        self.invoices
            .iter()
            .filter(|i| i.patient_id == patient)
            .collect()
    }

    /// Une facture du praticien connecté, ou du praticien retiré affiché.
    fn invoice(&self, id: i64) -> Option<&Invoice> {
        self.invoices
            .iter()
            .chain(&self.owner_invoices)
            .find(|i| i.id == Some(id))
    }

    /// Les factures de la page « Factures » : celles du praticien connecté,
    /// ou celles du praticien retiré choisi par un administrateur.
    fn page_invoices(&self) -> &[Invoice] {
        match self.invoice_owner {
            Some(_) => &self.owner_invoices,
            None => &self.invoices,
        }
    }

    /// Les praticiens retirés qui ont des factures (choix « Factures de »),
    /// pour un administrateur seulement. `owners` : les praticiens qui ont
    /// au moins une facture.
    fn retired_with_invoices(&self, owners: &std::collections::HashSet<i64>) -> Vec<(i64, String)> {
        if !self.is_admin() {
            return Vec::new();
        }
        self.practitioners
            .iter()
            .filter(|p| !p.is_active())
            .filter_map(|p| Some((p.id?, p.full_name())))
            .filter(|(id, _)| owners.contains(id))
            .collect()
    }

    /// La facture en vigueur d'une consultation (ni avoir, ni annulée).
    fn active_invoice(&self, consultation_id: i64) -> Option<&Invoice> {
        self.invoices.iter().find(|i| {
            i.consultation_id == Some(consultation_id) && !i.is_credit_note() && !i.is_cancelled()
        })
    }

    /// « Non facturée » : enregistre le motif (et clôture si l'on clôturait).
    fn confirm_not_billed(&mut self) {
        let Some(form) = &mut self.closing else {
            return;
        };
        let reason = match form.reason() {
            Ok(reason) => reason,
            Err(message) => {
                form.error = Some(message);
                return;
            }
        };
        let mode = form.mode;
        let Some(editor) = &mut self.editor else {
            return;
        };
        if let Some(id) = editor.id()
            && self
                .invoices
                .iter()
                .any(|i| i.consultation_id == Some(id) && !i.is_credit_note() && !i.is_cancelled())
        {
            return; // facturée : il faut d'abord un avoir
        }
        editor.set_not_billed_reason(reason);
        if mode == ClosingMode::Closing {
            editor.mark_closed();
        }
        self.save_editor();
        self.closing = None;
    }

    /// Émet la facture de la consultation ouverte, puis la clôture si l'on
    /// clôturait. En cas d'erreur, la consultation reste telle quelle.
    fn issue_invoice(&mut self) {
        let Some(practitioner) = self.practitioner().cloned() else {
            return;
        };
        let Some(practitioner_id) = practitioner.id else {
            return;
        };
        let consultation = self.editor.as_ref().map(|e| e.consultation());
        let Some((issuer, cabinet_id)) = self.issuer_for(consultation.as_ref()) else {
            return;
        };
        if !issuer.missing_for_invoicing().is_empty() {
            return; // l'interface ne propose pas de facturer dans ce cas
        }
        let Some(form) = &mut self.closing else {
            return;
        };
        let draft = &form.draft;
        // `and_then` enchaîne les deux vérifications : la première erreur gagne.
        let checked = draft.label().and_then(|label| Ok((label, draft.amount()?)));
        let (label, amount) = match checked {
            Ok(values) => values,
            Err(message) => {
                form.error = Some(message);
                return;
            }
        };
        let (method, paid, rate) = (draft.method, draft.paid, draft.rate.clone());
        let mode = form.mode;
        // `.cloned()` : on copie le patient pour ne plus emprunter `self`.
        let Some(patient) = self.selected_patient().cloned() else {
            return;
        };
        let Some(patient_id) = patient.id else { return };

        // On enregistre la saisie, sans clôturer : la clôture n'a lieu
        // qu'une fois la facture émise.
        self.save_editor();
        let Some(consultation) = self.editor.as_ref().map(|e| e.consultation()) else {
            return;
        };
        if consultation
            .id
            .is_some_and(|id| self.active_invoice(id).is_some())
        {
            return; // déjà facturée
        }

        let now = Local::now();
        let new = NewInvoice {
            practitioner_id,
            cabinet_id,
            patient_id,
            consultation_id: consultation.id,
            amount,
            payment_method: method,
            // `bool::then` : Some(date) si réglée, None sinon.
            paid_on: paid.then(|| now.date_naive()),
            snapshot: Snapshot {
                issuer,
                patient: PatientSnapshot::from(&patient),
                label,
                service_date: consultation.date.date(),
                rate,
                original_number: None,
                replaces: None,
            },
        };

        match self.db.issue_invoice(
            &new,
            now.naive_local(),
            db::Numbering::from(&practitioner.profile),
        ) {
            Ok(invoice) => {
                self.closing = None;
                // Facturée : plus de motif de non-facturation, et clôturée.
                if let Some(editor) = &mut self.editor {
                    editor.set_not_billed_reason(String::new());
                    if mode == ClosingMode::Closing {
                        editor.mark_closed();
                    }
                }
                self.save_editor();
                self.reload_invoices();
                self.export_pdf(&invoice, None, "Facture");
            }
            Err(e) => {
                if let Some(form) = &mut self.closing {
                    form.error = Some(format!("Émission impossible : {e}"));
                }
            }
        }
    }

    fn cancel_invoice(&mut self, id: i64) {
        self.confirm_cancel = None;
        self.confirm_paid = None;
        match self.db.cancel_invoice(id, Local::now().naive_local()) {
            Ok(credit_note) => {
                self.reload_invoices();
                let cancels = self.invoice(id).map(|i| i.number());
                self.export_pdf(&credit_note, cancels, "Avoir");
            }
            Err(e) => self.notify_error(format!("Annulation impossible : {e}")),
        }
    }

    /// Écrit le PDF dans le dossier des factures et l'annonce par une notification.
    fn export_pdf(
        &mut self,
        invoice: &Invoice,
        cancels: Option<String>,
        what: &str,
    ) -> Option<PathBuf> {
        // Les images figées dans la facture, pas celles du profil actuel.
        let visuals = self.visuals(&invoice.snapshot.issuer);
        match pdf::export(invoice, cancels, &visuals, &self.dirs.invoices) {
            Ok(path) => {
                self.notify(format!(
                    "{what} {} émis(e) · {}",
                    invoice.number(),
                    path.display()
                ));
                Some(path)
            }
            Err(e) => {
                self.notify_error(format!(
                    "{what} {} émis(e), mais le PDF n'a pas pu être créé : {e}",
                    invoice.number()
                ));
                None
            }
        }
    }

    /// (Ré)génère le PDF d'une facture et l'ouvre dans la visionneuse du système.
    fn open_invoice_pdf(&mut self, id: i64) {
        let Some(invoice) = self.invoice(id).cloned() else {
            return;
        };
        // Pour un avoir, on rappelle le numéro de la facture annulée.
        let cancels = invoice
            .cancels
            .and_then(|c| self.invoice(c))
            .map(|i| i.number());
        let visuals = self.visuals(&invoice.snapshot.issuer);
        match pdf::export(&invoice, cancels, &visuals, &self.dirs.invoices) {
            Ok(path) => {
                if let Err(e) = open::that_detached(&path) {
                    self.notify_error(format!("Impossible d'ouvrir {} : {e}", path.display()));
                }
            }
            Err(e) => self.notify_error(format!("PDF impossible : {e}")),
        }
    }

    // ───────────────────────── Mon profil ─────────────────────────

    fn update_profile(&mut self, message: ProfileMessage) -> Task<Message> {
        match message {
            ProfileMessage::Save(Section::Password) => self.change_password(),
            ProfileMessage::Save(Section::Mail) => self.save_mail(),
            ProfileMessage::Save(Section::AutoUnlock) => self.save_auto_unlock(),
            ProfileMessage::MailTest => return self.test_mail(),
            ProfileMessage::MailForget => self.forget_mail(),
            ProfileMessage::Save(section) => self.save_profile(section),
            ProfileMessage::ThemePicked(theme) => {
                // La teinte préférée suit le praticien : appliquée si le
                // nouveau thème la propose, sinon l'accent d'origine, et
                // toujours enregistrée pour un thème suivant.
                self.set_theme_animated(Look::new(theme, self.theme.hue));
                self.change_profile(|p| p.theme = theme.code().to_string());
            }
            ProfileMessage::AccentPicked(hue) => {
                self.set_theme_animated(Look::new(self.theme.theme, Some(hue)));
                self.change_profile(|p| p.accent = hue.code().to_string());
            }
            ProfileMessage::AnimationsPicked(choice) => {
                self.change_profile(|p| p.animations = choice.code().to_string());
            }
            ProfileMessage::MailBody(action) => {
                if let Some(form) = &mut self.profile_form {
                    form.update(ProfileMessage::MailBody(action));
                }
            }
            ProfileMessage::DefaultCabinetPicked(choice) => {
                self.change_profile(|p| p.default_cabinet = Some(choice.id));
            }
            ProfileMessage::PickImage(slot) => {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title(format!("{} (PNG, JPEG ou PDF)", slot.label()))
                    .add_filter("Image ou PDF", &["png", "jpg", "jpeg", "pdf"]);
                return Task::perform(dialog.pick_file(), move |file| {
                    Message::ImageChosen(slot, file.map(|f| f.path().to_path_buf()))
                });
            }
            ProfileMessage::RemoveImage(slot) => self.set_image(slot, None),
            ProfileMessage::PreviewInvoice => {
                let Some((issuer, _)) = self.issuer_for(None) else {
                    return Task::none();
                };
                let Some(rate) = self.practitioner().map(|p| p.profile.default_rate()) else {
                    return Task::none();
                };
                let visuals = self.visuals(&issuer);
                match pdf::preview(&issuer, &rate, &visuals) {
                    Ok(path) => {
                        if let Err(e) = open::that_detached(&path) {
                            self.notify_error(format!(
                                "Impossible d'ouvrir {} : {e}",
                                path.display()
                            ));
                        }
                    }
                    Err(e) => self.notify_error(format!("Aperçu impossible : {e}")),
                }
            }
            other => {
                if let Some(form) = &mut self.profile_form {
                    form.update(other);
                }
            }
        }
        Task::none()
    }

    /// Enregistre une carte de « Mon profil ».
    fn save_profile(&mut self, section: Section) {
        let Some(current) = self.practitioner().cloned() else {
            return;
        };
        // Premier temps : le formulaire prépare le praticien modifié. (Son
        // emprunt se termine avec le bloc, ce qui libère `self` ensuite.)
        let prepared = match &mut self.profile_form {
            Some(form) => form.save(section, &current),
            None => return,
        };
        let Some(practitioner) = prepared else { return }; // erreur affichée dans la carte

        let result = self.db.update_practitioner(&practitioner);
        let Some(form) = &mut self.profile_form else {
            return;
        };
        match result {
            Ok(()) => {
                form.mark_saved(section);
                if let Some(session) = &mut self.session {
                    session.practitioner = practitioner;
                }
                self.reload_people();
            }
            Err(e) => form.mark_failed(section, format!("Enregistrement impossible : {e}")),
        }
    }

    /// Carte « Connexion sur cet ordinateur » : range le mot de passe dans
    /// le trousseau (après l'avoir vérifié), ou l'en retire.
    fn save_auto_unlock(&mut self) {
        let Some(id) = self.practitioner().and_then(|p| p.id) else {
            return;
        };
        let key = self.login_key(id);
        let Some(form) = &mut self.profile_form else {
            return;
        };
        let password = form.take_auto_unlock_password();
        if !form.auto_unlock {
            match self.login_secrets.delete(&key) {
                Ok(()) => {
                    form.set_auto_unlock_known(false);
                    form.mark_saved(Section::AutoUnlock);
                }
                Err(e) => {
                    form.mark_failed(Section::AutoUnlock, format!("Trousseau indisponible : {e}"))
                }
            }
            return;
        }
        if !self.db.check_password(id, &password).unwrap_or(false) {
            form.mark_failed(Section::AutoUnlock, "Mot de passe incorrect.".into());
            return;
        }
        match self.login_secrets.set(&key, &password) {
            Ok(()) => {
                form.set_auto_unlock_known(true);
                form.mark_saved(Section::AutoUnlock);
            }
            Err(e) => {
                form.mark_failed(Section::AutoUnlock, format!("Trousseau indisponible : {e}"))
            }
        }
    }

    fn change_password(&mut self) {
        let Some(practitioner) = self.practitioner().cloned() else {
            return;
        };
        let Some(id) = practitioner.id else { return };
        let Some(form) = &mut self.profile_form else {
            return;
        };
        let Some((current, new)) = form.password_change() else {
            return;
        };
        // L'ancien mot de passe est exigé, pour qu'une session laissée ouverte
        // ne permette pas de s'approprier le compte.
        if practitioner.has_password && !self.db.check_password(id, &current).unwrap_or(false) {
            form.mark_failed(Section::Password, "Mot de passe actuel incorrect.".into());
            return;
        }
        match self.db.set_password(id, &new) {
            Ok(()) => {
                form.mark_saved(Section::Password);
                if let Some(session) = &mut self.session {
                    session.practitioner.has_password = true;
                }
                // Connexion sans saisie active : le secret suit le mot de passe.
                let key = self.login_key(id);
                if matches!(self.login_secrets.get(&key), Ok(Some(_)))
                    && let Err(e) = self.login_secrets.set(&key, &new)
                {
                    self.notify_error(format!(
                        "Mot de passe changé, mais le trousseau n'a pas pu être mis à jour : {e}"
                    ));
                }
            }
            Err(e) => form.mark_failed(
                Section::Password,
                format!("Enregistrement impossible : {e}"),
            ),
        }
    }

    // ───────────────────── Tampon et signature ─────────────────────

    /// Le tampon et la signature d'un émetteur : ceux du profil pour une
    /// nouvelle facture, ou ceux figés dans une facture émise.
    fn visuals(&self, issuer: &Issuer) -> pdf::Visuals {
        let load = |id: Option<i64>| id.and_then(|id| self.db.image(id).ok());
        pdf::Visuals {
            stamp: load(issuer.stamp_image),
            signature: load(issuer.signature_image),
        }
    }

    /// Lit, contrôle et enregistre une image ; renvoie son numéro.
    fn import_image(&self, path: &std::path::Path) -> Result<i64, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("lecture de {} impossible : {e}", path.display()))?;
        let image = StoredImage::from_file_bytes(bytes)?;
        pdf::check_image(&image)?;
        self.db.insert_image(&image).map_err(|e| e.to_string())
    }

    /// Change l'image d'un emplacement (ou la retire avec `None`) et enregistre.
    fn set_image(&mut self, slot: Slot, id: Option<i64>) {
        self.change_profile(|p| match slot {
            Slot::Stamp => p.stamp_image = id,
            Slot::Signature => p.signature_image = id,
        });
        self.refresh_image_previews();
    }

    fn refresh_image_previews(&mut self) {
        let ids = self
            .practitioner()
            .map(|p| (p.profile.stamp_image, p.profile.signature_image));
        let (stamp, signature) = ids.unwrap_or_default();
        let preview = |id: Option<i64>| {
            let image = self.db.image(id?).ok()?;
            Some(match image.format {
                ImageFormat::Pdf => ImagePreview::Pdf,
                ImageFormat::Png | ImageFormat::Jpg => {
                    ImagePreview::Picture(iced::widget::image::Handle::from_bytes(image.data))
                }
            })
        };
        self.stamp_preview = preview(stamp);
        self.signature_preview = preview(signature);
    }

    // ───────────────────────── Paramètres ─────────────────────────

    // ───────────────────── Modèles de consultation ─────────────────────

    fn update_templates(&mut self, message: TemplatesMessage) -> Task<Message> {
        match message {
            TemplatesMessage::Edit(field, action) => {
                if let Some(form) = &mut self.templates_form {
                    form.update(TemplatesMessage::Edit(field, action));
                }
            }
            TemplatesMessage::Select(id) => {
                if let Some(t) = self.templates.iter().find(|t| t.id == Some(id)).cloned() {
                    self.open_template_form(t);
                }
            }
            TemplatesMessage::New => {
                if let Some(practitioner_id) = self.practitioner_id() {
                    self.open_template_form(Template::new(practitioner_id, ""));
                }
            }
            TemplatesMessage::Save => self.save_template(),
            TemplatesMessage::Duplicate => self.duplicate_template(),
            TemplatesMessage::Delete => self.delete_template(),
            message => {
                if let Some(form) = &mut self.templates_form {
                    form.update(message);
                }
            }
        }
        Task::none()
    }

    /// Ouvre un modèle dans le formulaire, sauf si celui qui est ouvert a des
    /// modifications non enregistrées : on ne les jette pas en silence.
    fn open_template_form(&mut self, template: Template) {
        if let Some(form) = &mut self.templates_form
            && form.dirty
        {
            form.error =
                Some("Enregistrez ou annulez d'abord les modifications de ce modèle.".to_string());
            return;
        }
        self.templates_form = Some(TemplateForm::new(template));
    }

    fn save_template(&mut self) {
        let Some(form) = &mut self.templates_form else {
            return;
        };
        let template = form.to_template();
        if let Err(e) = template.validate() {
            form.error = Some(e.message());
            return;
        }
        let result = match template.id {
            Some(id) => self.db.update_template(&template).map(|()| id),
            None => self.db.insert_template(&template),
        };
        match result.and_then(|id| self.db.template(id)) {
            Ok(saved) => {
                self.templates_form = Some(TemplateForm::new(saved));
                self.reload_templates();
                self.notify("Modèle enregistré.".to_string());
            }
            Err(e) => form.error = Some(db::describe(&e, "Enregistrement impossible")),
        }
    }

    fn duplicate_template(&mut self) {
        let Some(id) = self.templates_form.as_ref().and_then(TemplateForm::id) else {
            return;
        };
        match self
            .db
            .duplicate_template(id)
            .and_then(|copy| self.db.template(copy))
        {
            Ok(copy) => {
                self.notify(format!("Copie créée : « {} ».", copy.name));
                self.templates_form = Some(TemplateForm::new(copy));
                self.reload_templates();
            }
            Err(e) => self.notify_error(format!("Copie impossible : {e}")),
        }
    }

    fn delete_template(&mut self) {
        let Some(id) = self.templates_form.as_ref().and_then(TemplateForm::id) else {
            return;
        };
        match self.db.delete_template(id) {
            Ok(()) => {
                self.reload_templates();
                self.templates_form = self.templates.first().cloned().map(TemplateForm::new);
                self.notify("Modèle supprimé.".to_string());
            }
            Err(e) => self.notify_error(format!("Suppression impossible : {e}")),
        }
    }

    fn update_settings(&mut self, message: SettingsMessage) -> Task<Message> {
        match message {
            SettingsMessage::EditCabinet(id) => {
                let cabinet = self.cabinets.iter().find(|c| c.id == Some(id)).cloned();
                let siret = self
                    .practitioner_id()
                    .and_then(|p| self.siret_for(p, id))
                    .unwrap_or_default();
                if let (Some(cabinet), Some(form)) = (cabinet, &mut self.settings_form) {
                    form.cabinet = Some(CabinetEditor::new(cabinet, siret));
                }
            }
            SettingsMessage::NewCabinet => {
                if let Some(form) = &mut self.settings_form {
                    form.cabinet = Some(CabinetEditor::new(Cabinet::default(), String::new()));
                }
            }
            SettingsMessage::SaveCabinet => self.save_cabinet(),
            SettingsMessage::Admin(message) => self.update_admin(message),
            SettingsMessage::AddPractitioner => self.add_practitioner(),
            SettingsMessage::SaveBackupSettings => self.save_backup_settings(),
            SettingsMessage::BackupNow => match self.auto_backup() {
                Ok(path) => self.notify(format!("Sauvegarde enregistrée : {}", path.display())),
                Err(e) => self.notify_error(format!("Sauvegarde impossible : {e}")),
            },
            SettingsMessage::ExportBackup => {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Exporter une sauvegarde")
                    .set_file_name(backup::export_file_name(Local::now().naive_local()))
                    .add_filter("Sauvegarde Osteo", &[backup::EXTENSION]);
                // `Task::perform` lance le dialogue sans bloquer l'interface ;
                // son résultat reviendra sous forme de message.
                return Task::perform(dialog.save_file(), |file| {
                    Message::ExportTo(file.map(|f| f.path().to_path_buf()))
                });
            }
            SettingsMessage::PickRestore => {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Restaurer une sauvegarde")
                    .set_directory(self.backup_dir())
                    .add_filter("Sauvegarde Osteo", &[backup::EXTENSION]);
                return Task::perform(dialog.pick_file(), |file| {
                    Message::RestoreChosen(file.map(|f| f.path().to_path_buf()))
                });
            }
            SettingsMessage::PickBackupDir => {
                let dialog = rfd::AsyncFileDialog::new().set_title("Dossier des sauvegardes");
                return Task::perform(dialog.pick_folder(), |folder| {
                    Message::BackupDirChosen(folder.map(|f| f.path().to_path_buf()))
                });
            }
            SettingsMessage::StartImport => match self.db.is_empty_for_import() {
                Ok(true) => self.import = Some(ImportScreen::ChooseSource),
                Ok(false) => self.notify_error(
                    "L'import n'est possible que dans un Osteo sans patient ni facture.".into(),
                ),
                Err(e) => self.notify_error(format!("Lecture de la base impossible : {e}")),
            },
            SettingsMessage::OpenBackupDir => {
                let dir = self.backup_dir();
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = open::that_detached(&dir) {
                    self.notify_error(format!("Impossible d'ouvrir {} : {e}", dir.display()));
                }
            }
            SettingsMessage::ConfirmRestore => self.restore(),
            SettingsMessage::AbortRestore => self.restore_candidate = None,
            other => {
                if let Some(form) = &mut self.settings_form {
                    form.update(other);
                }
            }
        }
        Task::none()
    }

    fn save_cabinet(&mut self) {
        let Some(practitioner_id) = self.practitioner_id() else {
            return;
        };
        let Some(editor) = self.settings_form.as_mut().and_then(|f| f.cabinet.as_mut()) else {
            return;
        };
        let (cabinet, siret) = match editor.validate() {
            Ok(values) => values,
            Err(message) => {
                editor.error = Some(message);
                return;
            }
        };
        // Un non-administrateur n'enregistre que son SIRET, et ne crée rien.
        let is_admin = self.is_admin();
        if !is_admin && cabinet.id.is_none() {
            self.notify_error("Réservé à l'administrateur.".into());
            return;
        }
        let saved = (|| -> db::Result<i64> {
            let id = match cabinet.id {
                Some(id) => {
                    if is_admin {
                        self.db.update_cabinet(&cabinet)?;
                    }
                    id
                }
                None => self.db.insert_cabinet(&cabinet)?,
            };
            self.db.set_membership(practitioner_id, id, &siret)?;
            Ok(id)
        })();
        match saved {
            Ok(id) => {
                self.reload_people();
                if let Some(form) = &mut self.settings_form {
                    form.cabinet = None;
                }
                // Le cabinet actuel a été modifié : la session le reflète.
                if let Some(session) = &mut self.session
                    && session.cabinet.as_ref().and_then(|c| c.id) == Some(id)
                {
                    session.cabinet = self.cabinets.iter().find(|c| c.id == Some(id)).cloned();
                }
                self.notify("Cabinet enregistré.".into());
            }
            Err(e) => {
                if let Some(editor) = self.settings_form.as_mut().and_then(|f| f.cabinet.as_mut()) {
                    editor.error = Some(format!("Enregistrement impossible : {e}"));
                }
            }
        }
    }

    fn add_practitioner(&mut self) {
        let Some(form) = &mut self.settings_form else {
            return;
        };
        let (practitioner, password) = match form.new_practitioner.validate() {
            Ok(values) => values,
            Err(message) => {
                form.new_practitioner.error = Some(message);
                return;
            }
        };
        let result = self.db.insert_practitioner(&practitioner, &password);
        let Some(form) = &mut self.settings_form else {
            return;
        };
        match result {
            Ok(_) => {
                form.new_practitioner = Default::default();
                form.new_practitioner.added = Some(practitioner.full_name());
                self.reload_people();
            }
            Err(e) => form.new_practitioner.error = Some(format!("Création impossible : {e}")),
        }
    }

    fn save_backup_settings(&mut self) {
        let prepared = match &mut self.settings_form {
            Some(form) => form.save_backups(&self.settings),
            None => return,
        };
        let Some(settings) = prepared else { return };
        match self.db.save_settings(&settings) {
            Ok(()) => {
                self.settings = settings;
                if let Some(form) = &mut self.settings_form {
                    form.mark_backups_saved();
                }
                self.refresh_backup_status(); // le dossier a pu changer
            }
            Err(e) => self.notify_error(format!("Enregistrement impossible : {e}")),
        }
    }

    // ───────────────────────── Sauvegardes ─────────────────────────

    /// Le dossier des sauvegardes automatiques en vigueur.
    fn backup_dir(&self) -> PathBuf {
        if self.settings.backup_dir.is_empty() {
            self.dirs.backups.clone()
        } else {
            PathBuf::from(&self.settings.backup_dir)
        }
    }

    fn refresh_backup_status(&mut self) {
        let list = backup::list_auto(&self.backup_dir());
        self.last_backup = list.first().map(|(_, date)| *date);
        self.backup_count = list.len();
    }

    /// Écrit une sauvegarde automatique, puis supprime les plus anciennes.
    fn auto_backup(&mut self) -> Result<PathBuf, String> {
        let dir = self.backup_dir();
        let path = dir.join(backup::auto_file_name(Local::now().naive_local()));
        self.db.backup_to(&path).map_err(|e| e.to_string())?;
        backup::rotate(&dir, self.settings.backup_keep.max(1) as usize);
        self.changes_at_backup = self.db.total_changes();
        self.refresh_backup_status();
        Ok(path)
    }

    /// Remplace les données par la sauvegarde choisie, après une copie de
    /// sécurité des données actuelles, puis revient à l'écran de connexion.
    fn restore(&mut self) {
        let Some((path, _)) = self.restore_candidate.take() else {
            return;
        };
        self.close_editor();

        let safety = self
            .backup_dir()
            .join(backup::safety_file_name(Local::now().naive_local()));
        if let Err(e) = self.db.backup_to(&safety) {
            self.notify_error(format!(
                "Restauration annulée : la copie de sécurité a échoué ({e})"
            ));
            return;
        }

        match self.db.restore_from(&path) {
            Ok(_) => {
                self.settings = self.db.settings().unwrap_or_default();
                self.reload_patients();
                self.selected = None;
                self.consultations.clear();
                self.changes_at_backup = self.db.total_changes();
                self.refresh_backup_status();
                // Les praticiens ont pu changer : on se reconnecte.
                self.lock();
                self.notify(format!(
                    "Données restaurées depuis {}. Copie de sécurité des données précédentes : {}",
                    path.display(),
                    safety.display()
                ));
            }
            Err(e) => self.notify_error(format!("Restauration impossible : {e}")),
        }
    }

    // ───────────────────────── E-mail ─────────────────────────

    /// Un mot de passe est-il déjà dans le trousseau pour cette messagerie ?
    fn mail_password_known(&self, settings: &mail::MailSettings) -> bool {
        settings.is_configured() && matches!(self.secrets.get(&settings.secret_key()), Ok(Some(_)))
    }

    /// Envoie un e-mail sans figer l'interface (dans un fil à part ; tout de
    /// suite en test), puis transforme le résultat en message.
    fn send_mail(
        &mut self,
        account: Account,
        outgoing: OutgoingMail,
        done: impl Fn(Result<(), MailError>) -> Message + Send + 'static,
    ) -> Task<Message> {
        let mailer = self.mailer.clone();
        if self.mail_inline {
            let result = mailer.send(&account, &outgoing);
            return self.update(done(result));
        }
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(mailer.send(&account, &outgoing));
        });
        Task::perform(
            async move {
                rx.await
                    .unwrap_or_else(|_| Err(MailError::Other("envoi interrompu".into())))
            },
            done,
        )
    }

    /// « Mon profil » : enregistre la messagerie ; le mot de passe saisi part
    /// au trousseau, jamais en base.
    fn save_mail(&mut self) {
        let Some(current) = self.practitioner().cloned() else {
            return;
        };
        let Some(form) = &mut self.profile_form else {
            return;
        };
        let Some(practitioner) = form.save(Section::Mail, &current) else {
            return;
        };
        let password = form.take_mail_password();
        let key = practitioner.profile.mail.secret_key();
        if !password.is_empty()
            && let Err(e) = self.secrets.set(&key, &password)
        {
            if let Some(form) = &mut self.profile_form {
                form.mark_failed(Section::Mail, e.to_string());
            }
            return;
        }
        let known = self.mail_password_known(&practitioner.profile.mail);
        let result = self.db.update_practitioner(&practitioner);
        let Some(form) = &mut self.profile_form else {
            return;
        };
        match result {
            Ok(()) => {
                form.mark_saved(Section::Mail);
                form.mail_password_known = known;
                form.mail_note = None;
                if let Some(session) = &mut self.session {
                    session.practitioner = practitioner;
                }
                self.reload_people();
            }
            Err(e) => form.mark_failed(Section::Mail, format!("Enregistrement impossible : {e}")),
        }
    }

    /// Le compte d'envoi du praticien connecté, mot de passe compris.
    /// `typed` : mot de passe saisi à l'instant (prioritaire sur le trousseau).
    fn mail_account(&self, typed: &str) -> Result<Account, MailError> {
        let settings = self
            .practitioner()
            .map(|p| p.profile.mail.clone())
            .unwrap_or_default();
        if !settings.is_configured() {
            return Err(MailError::NotConfigured);
        }
        let password = if typed.is_empty() {
            match self.secrets.get(&settings.secret_key()) {
                Ok(Some(p)) => p,
                Ok(None) => return Err(MailError::NoPassword),
                Err(e) => return Err(MailError::Other(e.to_string())),
            }
        } else {
            typed.to_string()
        };
        Ok(Account { settings, password })
    }

    fn test_mail(&mut self) -> Task<Message> {
        let account = match self.mail_account("") {
            Ok(a) => a,
            Err(e) => {
                if let Some(form) = &mut self.profile_form {
                    form.mail_note = Some((false, e.to_string()));
                }
                return Task::none();
            }
        };
        let s = &account.settings;
        let outgoing = OutgoingMail {
            to: s.from_address.clone(),
            subject: "Osteo : e-mail d'essai".into(),
            body: "Bonjour,\n\nCet e-mail d'essai confirme qu'Osteo peut envoyer vos factures depuis cette adresse.\n\nOsteo".into(),
            attachment_name: String::new(),
            pdf: Vec::new(),
        };
        if let Some(form) = &mut self.profile_form {
            form.mail_busy = true;
            form.mail_note = None;
        }
        self.send_mail(account, outgoing, Message::MailTested)
    }

    fn mail_tested(&mut self, result: Result<(), MailError>) {
        let address = self
            .practitioner()
            .map(|p| p.profile.mail.from_address.clone())
            .unwrap_or_default();
        if result.is_ok() {
            let now = Local::now()
                .naive_local()
                .with_nanosecond(0)
                .unwrap_or_default();
            self.change_profile(|p| p.mail.verified_at = Some(now));
        }
        if let Some(form) = &mut self.profile_form {
            form.mail_busy = false;
            form.mail_note = Some(match result {
                Ok(()) => (true, format!("✓ E-mail d'essai envoyé à {address}.")),
                Err(e) => (false, e.to_string()),
            });
            if let Some(p) = self.session.as_ref().map(|s| &s.practitioner) {
                form.reset_mail(p);
            }
        }
    }

    fn forget_mail(&mut self) {
        let Some(settings) = self.practitioner().map(|p| p.profile.mail.clone()) else {
            return;
        };
        if let Err(e) = self.secrets.delete(&settings.secret_key()) {
            self.notify_error(e.to_string());
        }
        self.change_profile(|p| p.mail = mail::MailSettings::default());
        if let (Some(form), Some(session)) = (&mut self.profile_form, &self.session) {
            form.reset_mail(&session.practitioner);
            form.mail_password_known = false;
            form.mail_note = Some((true, "Messagerie déconnectée.".into()));
        }
    }

    /// Ouvre la fenêtre d'envoi d'une facture, pré-remplie.
    fn open_send_invoice(&mut self, id: i64) {
        let Some(invoice) = self.invoice(id).cloned() else {
            return;
        };
        let Some(settings) = self.practitioner().map(|p| p.profile.mail.clone()) else {
            return;
        };
        if !settings.is_configured() {
            self.notify_error(MailError::NotConfigured.to_string());
            return;
        }
        // L'adresse actuelle du patient, à défaut celle figée sur la facture.
        let patient_email = self
            .patients
            .iter()
            .find(|p| p.id == Some(invoice.patient_id))
            .map(|p| p.email.clone())
            .unwrap_or_default();
        let to = if patient_email.trim().is_empty() {
            invoice.snapshot.patient.email.clone()
        } else {
            patient_email.clone()
        };
        let kind = if invoice.is_credit_note() {
            "l'avoir"
        } else {
            "la facture"
        };
        self.send_form = Some(SendForm {
            invoice_id: id,
            title: format!("Envoyer {kind} n° {}", invoice.number()),
            attachment_name: mail::attachment_name(&invoice),
            patient_email,
            to,
            subject: mail::fill_template(&settings.subject_template, &invoice),
            body: iced::widget::text_editor::Content::with_text(&mail::fill_template(
                &settings.body_template,
                &invoice,
            )),
            save_address: false,
            ask_password: !self.mail_password_known(&settings),
            password: String::new(),
            sending: false,
            error: None,
            history: self.db.invoice_email_history(id).unwrap_or_default(),
            cancelled: invoice.is_cancelled(),
        });
    }

    fn send_invoice(&mut self) -> Task<Message> {
        let Some(form) = &self.send_form else {
            return Task::none();
        };
        if !form.can_send() {
            return Task::none();
        }
        let (id, to, subject, body, typed) = (
            form.invoice_id,
            form.to.trim().to_string(),
            form.subject.clone(),
            form.body.text(),
            form.password.clone(),
        );
        let Some(invoice) = self.invoice(id).cloned() else {
            return Task::none();
        };
        let account = match self.mail_account(&typed) {
            Ok(a) => a,
            Err(e) => {
                if let Some(form) = &mut self.send_form {
                    form.error = Some(e.to_string());
                    form.ask_password |= e == MailError::NoPassword;
                }
                return Task::none();
            }
        };
        // La pièce jointe : exactement le PDF du bouton « PDF ».
        let cancels = invoice
            .cancels
            .and_then(|c| self.invoice(c))
            .map(|i| i.number());
        let visuals = self.visuals(&invoice.snapshot.issuer);
        let pdf = match pdf::render(&invoice, cancels, &visuals) {
            Ok(bytes) => bytes,
            Err(e) => {
                if let Some(form) = &mut self.send_form {
                    form.error = Some(format!("PDF impossible : {e}"));
                }
                return Task::none();
            }
        };
        let outgoing = OutgoingMail {
            to: to.clone(),
            subject,
            body: body.trim_end().to_string(),
            attachment_name: mail::attachment_name(&invoice),
            pdf,
        };
        if let Some(form) = &mut self.send_form {
            form.sending = true;
            form.error = None;
        }
        self.send_mail(account, outgoing, move |result| Message::InvoiceSent {
            invoice_id: id,
            recipient: to.clone(),
            result,
        })
    }

    /// Le serveur a répondu : on note la tentative, puis on ferme la fenêtre
    /// (succès) ou on y affiche l'erreur.
    fn invoice_sent(&mut self, invoice_id: i64, recipient: String, result: Result<(), MailError>) {
        let Some(practitioner_id) = self.invoice(invoice_id).map(|i| i.practitioner_id) else {
            return;
        };
        let attempt = InvoiceEmail {
            id: 0,
            invoice_id,
            practitioner_id,
            sent_at: Local::now()
                .naive_local()
                .with_nanosecond(0)
                .unwrap_or_default(),
            recipient: recipient.clone(),
            ok: result.is_ok(),
            error: result
                .as_ref()
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default(),
        };
        if let Err(e) = self.db.insert_invoice_email(&attempt) {
            self.notify_error(format!("Enregistrement de l'envoi impossible : {e}"));
        }
        self.email_statuses = self.db.email_statuses(practitioner_id).unwrap_or_default();
        match result {
            Ok(()) => {
                let Some(form) = self.send_form.take() else {
                    return;
                };
                // Mot de passe saisi et validé par le serveur : au trousseau.
                if !form.password.is_empty()
                    && let Some(settings) = self.practitioner().map(|p| p.profile.mail.clone())
                    && let Err(e) = self.secrets.set(&settings.secret_key(), &form.password)
                {
                    self.notify_error(e.to_string());
                }
                if form.save_address && form.address_changed() {
                    self.save_patient_email(invoice_id, recipient.trim());
                }
                self.notify(format!("Facture envoyée à {recipient}."));
            }
            Err(e) => {
                let history = self
                    .db
                    .invoice_email_history(invoice_id)
                    .unwrap_or_default();
                if let Some(form) = &mut self.send_form {
                    form.sending = false;
                    form.error = Some(e.to_string());
                    form.history = history;
                }
            }
        }
    }

    fn save_patient_email(&mut self, invoice_id: i64, email: &str) {
        let Some(patient_id) = self.invoice(invoice_id).map(|i| i.patient_id) else {
            return;
        };
        let Some(mut patient) = self
            .patients
            .iter()
            .find(|p| p.id == Some(patient_id))
            .cloned()
        else {
            return;
        };
        patient.email = email.to_string();
        match self.db.update_patient(&patient) {
            Ok(()) => self.refresh_patient(patient_id),
            Err(e) => self.notify_error(format!("Enregistrement de l'adresse impossible : {e}")),
        }
    }

    // ───────────────────────── Export CSV ─────────────────────────

    /// Écrit l'export CSV de la sélection actuelle. Le fichier est d'abord
    /// écrit à côté, puis renommé : jamais de fichier à moitié écrit.
    fn write_csv(&mut self, mut path: PathBuf, anonymized: bool) {
        if path.extension().is_none() {
            path.set_extension("csv");
        }
        let rows = self.invoice_selection.apply(self.page_invoices());
        let content = invoicing::csv::to_csv(&rows, self.page_invoices(), anonymized);
        let tmp = path.with_extension("csv.tmp");
        let result = std::fs::write(&tmp, content).and_then(|()| std::fs::rename(&tmp, &path));
        match result {
            Ok(()) => self.notify(format!("Export enregistré : {}", path.display())),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                self.notify_error(format!("Export impossible : {e}"));
            }
        }
    }

    // ───────────────────────── Import ─────────────────────────

    fn update_import(&mut self, message: ImportMessage) -> Task<Message> {
        match message {
            ImportMessage::SourceChosen(source) => {
                let dialog = rfd::AsyncFileDialog::new().set_title(source.hint());
                return Task::perform(dialog.pick_folder(), |folder| {
                    Message::ImportFolderChosen(folder.map(|f| f.path().to_path_buf()))
                });
            }
            ImportMessage::LinkCurrent(choice) => {
                if let Some(ImportScreen::Summary { options, .. }) = &mut self.import {
                    options.link_current_to = choice;
                }
            }
            ImportMessage::Confirm => self.confirm_import(),
            ImportMessage::SaveReport => {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Enregistrer le compte rendu d'import")
                    .set_file_name("compte-rendu-import.txt");
                return Task::perform(dialog.save_file(), |file| {
                    Message::ImportReportSaveTo(file.map(|f| f.path().to_path_buf()))
                });
            }
            ImportMessage::Close => self.import = None,
        }
        Task::none()
    }

    fn import_analyzed(&mut self, result: Result<Arc<ImportPlan>, String>) {
        // L'import a pu être fermé pendant l'analyse : on ignore le résultat.
        if !matches!(self.import, Some(ImportScreen::Analyzing(_))) {
            return;
        }
        self.import = Some(match result {
            Ok(plan) => {
                // Présélection : le praticien LibreOsteo du même nom que vous.
                let me = self.practitioner().map(|p| p.full_name().to_lowercase());
                let link_current_to = plan
                    .practitioners
                    .iter()
                    .find(|p| Some(p.practitioner.full_name().to_lowercase()) == me)
                    .map(|p| p.source_id);
                ImportScreen::Summary {
                    analysis: plan.analysis(),
                    plan,
                    options: ImportOptions { link_current_to },
                }
            }
            Err(message) => ImportScreen::Failed(message),
        });
    }

    fn confirm_import(&mut self) {
        let Some(ImportScreen::Summary { plan, options, .. }) = &self.import else {
            return;
        };
        let (plan, options) = (plan.clone(), *options);
        match self.db.is_empty_for_import() {
            Ok(true) => {}
            Ok(false) => {
                self.import = Some(ImportScreen::Failed(
                    "L'import n'est possible que dans un Osteo sans patient ni facture.".into(),
                ));
                return;
            }
            Err(e) => {
                self.import = Some(ImportScreen::Failed(format!(
                    "Lecture de la base impossible : {e}"
                )));
                return;
            }
        }
        // Copie de sécurité d'abord : en cas de surprise, on peut revenir en arrière.
        let dir = self.backup_dir();
        let safety = dir.join(backup::pre_import_file_name(Local::now().naive_local()));
        if let Err(e) = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| self.db.backup_to(&safety).map_err(|e| e.to_string()))
        {
            self.import = Some(ImportScreen::Failed(format!(
                "Import annulé : la sauvegarde de sécurité a échoué ({e})"
            )));
            return;
        }
        let current = self.practitioner_id();
        match self.db.apply_import(&plan, &options, current) {
            Ok(mut report) => {
                report.backup = Some(safety);
                // L'historique importé ne doit pas apparaître « à facturer ».
                self.settings.imported_at = Some(Local::now().naive_local());
                if let Err(e) = self.db.save_settings(&self.settings) {
                    self.notify_error(format!("Enregistrement des paramètres impossible : {e}"));
                }
                self.reload_people();
                // Le profil du praticien connecté a pu changer (reprise de
                // la numérotation) : on le relit.
                if let (Some(id), Some(session)) = (current, &mut self.session)
                    && let Ok(fresh) = self.db.practitioner(id)
                {
                    session.practitioner = fresh;
                }
                self.reload_patients();
                self.reload_invoices();
                self.import = Some(ImportScreen::Done(report));
            }
            Err(e) => self.import = Some(ImportScreen::Failed(e)),
        }
    }

    // ───────────────────────── Affichage ─────────────────────────

    pub fn view(&self) -> Element<'_, Message> {
        let colors = self.colors();

        let screen: Element<'_, Message> = match &self.screen {
            Screen::Setup(form) => ui::auth::setup_view(colors, form).map(Message::Auth),
            Screen::Login(_) if self.unlocking => {
                ui::auth::unlocking_view(colors, Message::SkipAutoUnlock)
            }
            Screen::Login(form) => {
                ui::auth::login_view(colors, form, &self.practitioners, &self.cabinets)
                    .map(Message::Auth)
            }
            Screen::Main => {
                // Les fenêtres (envoi, suppression) s'ouvrent par-dessus la
                // page, sur un voile.
                let modal: Option<Element<'_, Message>> = if let (Some(sheet), Some(editor)) =
                    (&self.test_sheet, &self.editor)
                {
                    Some(
                        ui::test_sheet::view(colors, sheet, editor.clinical(), self.window_size)
                            .map(Message::TestSheet),
                    )
                } else if let Some(dialog) = &self.questionnaire_dialog {
                    Some(
                        ui::questionnaire_dialog::view(colors, dialog, self.window_size.height)
                            .map(Message::Questionnaire),
                    )
                } else if let Some(form) = &self.send_form {
                    Some(
                        ui::send_invoice::view(colors, form, self.window_size.height)
                            .map(Message::SendForm),
                    )
                } else if let Some(form) = &self.admin_form {
                    Some(ui::admin::view(colors, form, self.window_size.height).map(Message::Admin))
                } else {
                    self.delete_form.as_ref().map(|form| {
                        ui::delete_patient::view(
                            colors,
                            form,
                            &self.practitioner_names,
                            self.practitioner_id(),
                            self.window_size.height,
                        )
                        .map(Message::DeletePatient)
                    })
                };
                match modal {
                    Some(modal) => {
                        // À l'ouverture : le voile s'assombrit en fondu, la
                        // fenêtre apparaît en fondu en remontant de 8 px.
                        // Elle est utilisable dès la première image.
                        let t = self.motion.dialog_progress(self.now);
                        let modal = ui::motion::fade(modal, colors.surface, colors.shape.radius, t);
                        // Centrée : ce conteneur prend toute la largeur (la
                        // fenêtre est en `Fill` + largeur max).
                        let modal = container(modal)
                            .padding(iced::Padding {
                                top: (1.0 - t) * 16.0,
                                ..iced::Padding::ZERO
                            })
                            .center_x(Length::Fill);
                        iced::widget::stack![
                            self.main_view(),
                            iced::widget::opaque(
                                container(modal)
                                    .center(Length::Fill)
                                    .padding(ui::MODAL_MARGIN)
                                    .style(ui::style::backdrop(colors, t))
                            ),
                        ]
                        .into()
                    }
                    // Même forme qu'avec une fenêtre ouverte (pile dont
                    // l'écran est le premier enfant) : la page dessous garde
                    // son défilement à l'ouverture et à la fermeture.
                    None => iced::widget::stack![self.main_view()].into(),
                }
            }
        };

        // Les notifications flottent en haut à droite, par-dessus tout
        // (fenêtres comprises), sans rien décaler.
        iced::widget::stack![
            screen,
            ui::toast::view(colors, &self.toasts, Message::DismissToast, self.now),
        ]
        .into()
    }

    /// La disposition de l'écran, déduite de la taille de la fenêtre.
    fn layout(&self) -> Layout {
        Layout::for_window(self.window_size)
    }

    fn main_view(&self) -> Element<'_, Message> {
        let colors = self.colors();

        let content: Element<'_, Message> = match self.page {
            Page::Dashboard => {
                let today = Local::now().date_naive();
                let max_width = self
                    .layout()
                    .content_max_width(ui::layout::Content::ListPage);
                // `responsive` donne la largeur disponible : la page choisit
                // son nombre de colonnes en fonction.
                iced::widget::responsive(move |size| {
                    ui::dashboard::view(colors, &self.dashboard, today, size.width, max_width)
                        .map(Message::Dashboard)
                })
                .into()
            }
            Page::Patients => self.patients_view(),
            Page::Invoices => ui::invoices_view::view(
                colors,
                self.page_invoices(),
                &self.invoice_selection,
                &self.calendar,
                &self.email_statuses,
                self.confirm_cancel,
                self.confirm_paid,
                &self.invoice_pager,
                ui::invoices_view::owner_choices(&self.retired_owners),
                self.invoice_owner,
                self.layout(),
            ),
            Page::Settings if self.import.is_some() => match &self.import {
                Some(screen) => ui::import_view::view(colors, screen).map(Message::Import),
                None => space().into(),
            },
            Page::Settings => match &self.settings_form {
                Some(form) => {
                    let data = SettingsData {
                        cabinets: &self.cabinets,
                        current_cabinet: self
                            .session
                            .as_ref()
                            .and_then(|s| s.cabinet.as_ref())
                            .and_then(|c| c.id),
                        practitioners: &self.practitioners,
                        me: self.practitioner_id(),
                        is_admin: self.is_admin(),
                        backups: BackupStatus {
                            dir: self.backup_dir(),
                            last: self.last_backup,
                            count: self.backup_count,
                            pending_restore: self
                                .restore_candidate
                                .as_ref()
                                .map(|(p, i)| (p.as_path(), i)),
                        },
                    };
                    ui::settings_view::view(colors, form, data).map(Message::Settings)
                }
                None => ui::placeholder(colors, Page::Settings.label()),
            },
            Page::Profile => match (&self.profile_form, self.practitioner()) {
                (Some(form), Some(p)) => {
                    let status = ProfileStatus {
                        look: self.theme,
                        animations: p.profile.animations_enabled(),
                        stamp: self.stamp_preview.as_ref(),
                        signature: self.signature_preview.as_ref(),
                        cabinets: cabinet_choices(&self.cabinets),
                        default_cabinet: p.profile.default_cabinet,
                        has_password: p.has_password,
                    };
                    ui::profile_view::view(colors, form, status).map(Message::Profile)
                }
                _ => ui::placeholder(colors, Page::Profile.label()),
            },
            Page::Templates => ui::templates_view::view(
                colors,
                &self.templates,
                self.templates_form.as_ref(),
                self.layout(),
            )
            .map(Message::Templates),
        };

        let user = self.user_block();
        let rail = ui::sidebar::RailMotion {
            animated: self.motion.enabled(),
            pill: Page::ALL
                .contains(&self.page)
                .then(|| self.motion.rail_position(self.now)),
            hover: self.motion.rail_hover_levels(self.now),
        };
        let screen = row![
            ui::sidebar::view(colors, self.page, &user, &rail),
            ui::vline(colors),
            content
        ];
        // L'écran est toujours le premier enfant d'une pile, menu ouvert ou
        // non : si la racine changeait de forme (rangée seule ↔ pile), iced
        // recréerait l'état des widgets dessous et la page active
        // remonterait en haut à l'ouverture du menu.
        // Le menu reste dessiné pendant qu'il se referme.
        if !self.motion.user_menu_visible(user.menu_open, self.now) {
            return iced::widget::stack![screen].into();
        }
        // Le menu du praticien flotte à côté de son avatar, sans élargir le
        // rail. Un clic ailleurs le ferme (le calque transparent l'attrape
        // avant l'écran dessous).
        let outside = iced::widget::opaque(
            iced::widget::mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Message::ToggleUserMenu),
        );
        // Il « pousse » depuis l'avatar (dévoilement ancré en bas) en
        // apparaissant en fondu. Les marges sont à l'intérieur du dévoilement
        // pour que l'ombre du menu ne soit pas coupée.
        let t = self.motion.user_menu_progress(self.now);
        let popover = ui::motion::fade(
            ui::sidebar::user_menu(colors, self.page, &user),
            colors.surface,
            colors.shape.radius,
            t,
        );
        let popover = container(popover).padding(iced::Padding {
            top: 24.0,
            right: 24.0,
            bottom: 12.0,
            left: 8.0,
        });
        let menu = container(ui::reveal::reveal(popover, t, ui::reveal::Anchor::Bottom))
            .padding(iced::Padding {
                left: ui::layout::SIDEBAR_COMPACT,
                ..iced::Padding::ZERO
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .align_bottom(Length::Fill);
        if user.menu_open {
            iced::widget::stack![screen, outside, menu].into()
        } else {
            // En train de se refermer : les clics vont déjà à l'écran.
            iced::widget::stack![screen, menu].into()
        }
    }

    fn user_block(&self) -> UserBlock {
        let session = self.session.as_ref();
        let current_cabinet = session.and_then(|s| s.cabinet.as_ref()).and_then(|c| c.id);
        UserBlock {
            initials: session
                .map(|s| s.practitioner.initials())
                .unwrap_or_default(),
            name: session
                .map(|s| s.practitioner.short_name())
                .unwrap_or_default(),
            cabinet: session
                .and_then(|s| s.cabinet.as_ref())
                .map(|c| c.display_name())
                .unwrap_or_else(|| "Aucun cabinet".into()),
            menu_open: self.user_menu_open,
            cabinets: self
                .active_cabinets()
                .filter_map(|c| Some((c.id?, c.display_name(), c.id == current_cabinet)))
                .collect(),
        }
    }

    /// Les patients qui correspondent à la recherche, dans l'ordre de la liste.
    /// La saisie est analysée une seule fois, pas une fois par patient.
    fn visible_patients(&self) -> Vec<&Patient> {
        let query = SearchQuery::parse(&self.search);
        self.patients.iter().filter(|p| query.matches(p)).collect()
    }

    fn patients_view(&self) -> Element<'_, Message> {
        let colors = self.colors();
        let visible = self.visible_patients();
        // La recherche *ou* le dossier, jamais les deux.
        let nothing_open = self.selected.is_none() && self.form.is_none();
        let show_list = nothing_open || self.patient_list_requested;
        let show_main = !show_list;

        let list = show_list.then(|| {
            ui::patient_list::view(
                colors,
                ui::patient_list::PatientList {
                    patients: &visible,
                    total: self.patients.len(),
                    selected: self.selected,
                    highlighted: self.highlighted,
                    highlight_at: self
                        .motion
                        .enabled()
                        .then(|| self.motion.search_position(self.now)),
                    search: &self.search,
                    last_visits: &self.last_visits,
                    counts: &self.consultation_counts,
                    recent: if self.recent_shown() {
                        self.recent_patients()
                    } else {
                        Vec::new()
                    },
                    editing: self.form.is_some(),
                    database_empty: self.patients.is_empty(),
                    scroll: self.patient_scroll,
                },
            )
        });
        // Toujours trois emplacements (liste, filet, dossier), vides au
        // besoin : la forme de l'arbre ne change pas avec la disposition, et
        // Iced garde l'état des champs (dont le focus) au redimensionnement.
        let empty = || -> Element<'_, Message> { space().width(0).into() };
        let line = if show_list && show_main {
            ui::vline(colors)
        } else {
            empty()
        };
        let main: Element<'_, Message> = if show_main {
            container(self.dossier_or_form())
                .width(Length::Fill)
                .style(ui::style::filled(colors.background))
                .into()
        } else {
            empty()
        };
        row![list.unwrap_or_else(empty), line, main].into()
    }

    /// Le dossier du patient sélectionné, ou le formulaire patient s'il est
    /// ouvert (avec « ‹ Patients » en tête).
    fn dossier_or_form(&self) -> Element<'_, Message> {
        let colors = self.colors();
        // Le formulaire remplace le dossier quand il est ouvert.
        // `.map(Message::Form)` emballe chaque `FormMessage` émis par le
        // formulaire dans un `Message` de l'application.
        match &self.form {
            Some(form) => {
                let form = ui::patient_form::view(colors, form).map(Message::Form);
                iced::widget::column![
                    container(ui::patient_view::back_to_list(colors))
                        .padding(iced::Padding {
                            top: 16.0,
                            right: 32.0,
                            bottom: 0.0,
                            left: 32.0,
                        })
                        .width(Length::Fill)
                        .style(ui::style::filled(colors.background)),
                    form,
                ]
                .into()
            }
            // L'onglet « Factures » a besoin de la largeur disponible pour
            // placer les boutons : `responsive` la lui donne, et le recalcule
            // à chaque redimensionnement.
            None if self.tab == Tab::Invoices => iced::widget::responsive(move |size| {
                ui::patient_view::view(colors, self.dossier(Some(size.width)))
            })
            .into(),
            None => ui::patient_view::view(colors, self.dossier(None)),
        }
    }

    /// Le dossier du patient sélectionné ; `width` : largeur mesurée, pour
    /// l'onglet « Factures » seulement.
    fn dossier(&self, width: Option<f32>) -> Option<Dossier<'_>> {
        self.selected_patient().map(|patient| Dossier {
            patient,
            tab: self.tab,
            consultations: &self.consultations,
            editor: self.editor.as_ref(),
            suggestions: self
                .editor
                .as_ref()
                .map(|e| e.suggestions(&self.templates, Some(patient.birth_date)))
                .unwrap_or_default(),
            consultation_deletable: self.consultation_deletable(),
            history_form: self.history_form.as_ref(),
            documents: &self.documents,
            document_form: self.document_form.as_ref(),
            confirm_delete_document: self.confirm_delete_document,
            billing: self.billing(),
            practitioner_names: &self.practitioner_names,
            current_practitioner: self.practitioner_id(),
            invoices: self.patient_invoices(),
            email_statuses: &self.email_statuses,
            confirm_cancel: self.confirm_cancel,
            confirm_paid: self.confirm_paid,
            invoice_pager: &self.patient_invoice_pager,
            width,
            layout: self.layout(),
        })
    }

    /// Ce que le panneau de facturation doit afficher pour la consultation ouverte.
    fn billing(&self) -> Option<Billing<'_>> {
        let editor = self.editor.as_ref()?;
        let consultation_id = editor.id()?;
        Some(
            if let Some(invoice) = self.active_invoice(consultation_id) {
                Billing::Invoiced(invoice)
            } else if let Some(form) = &self.closing {
                let missing = self
                    .issuer_for(Some(&editor.consultation()))
                    .map(|(issuer, _)| issuer.missing_for_invoicing())
                    .unwrap_or_default();
                Billing::Form {
                    form,
                    rates: &self.practitioner()?.profile.rates,
                    missing,
                }
            } else if !editor.is_closed() {
                // En cours : la facturation se décide à la clôture.
                return None;
            } else if !editor.not_billed_reason().is_empty() {
                Billing::NotBilled(editor.not_billed_reason())
            } else {
                Billing::Undecided
            },
        )
    }

    pub fn theme(&self) -> Theme {
        crate::theme::iced_theme_for(self.colors(), &self.theme.label())
    }
}

/// Lit au plus `limit` octets d'un fichier : inutile de charger en mémoire un
/// fichier énorme qui sera de toute façon refusé. Un fichier illisible donne
/// un contenu vide, refusé lui aussi.
fn read_at_most(path: &std::path::Path, limit: usize) -> Vec<u8> {
    use std::io::Read;
    let mut data = Vec::new();
    // `take` limite la lecture ; `as u64` : `take` compte en octets sur 64 bits.
    match std::fs::File::open(path).and_then(|f| f.take(limit as u64).read_to_end(&mut data)) {
        Ok(_) => data,
        Err(_) => Vec::new(),
    }
}

/// Tests de comportement : on pilote l'application en lui envoyant des
/// messages, exactement comme le ferait l'interface, puis on vérifie la base.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Amount;
    use crate::model::consultation::{Status, TextField};
    use crate::model::image::TINY_PNG;
    use crate::ui::auth::{CabinetChoice, SetupField};
    use crate::ui::profile_view::{Field as ProfileField, RateField};
    use crate::ui::settings_view::{CabinetField, NewPractitionerField};
    use iced::widget::text_editor::{Action, Edit};

    const PASSWORD: &str = "motdepasse";

    impl Osteo {
        /// Texte de l'erreur affichée la plus récente.
        fn error(&self) -> Option<&str> {
            self.latest_toast(ToastKind::Error)
        }

        /// Texte de l'information affichée la plus récente.
        fn notice(&self) -> Option<&str> {
            self.latest_toast(ToastKind::Info)
        }

        fn latest_toast(&self, kind: ToastKind) -> Option<&str> {
            self.toasts
                .items()
                .iter()
                .rev()
                .find(|t| t.kind == kind)
                .map(|t| t.text.as_str())
        }
    }

    /// Des dossiers temporaires vides, propres à chaque test.
    fn test_dirs() -> Dirs {
        let base = std::env::temp_dir().join(format!(
            "osteo-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        Dirs {
            invoices: base.join("factures"),
            backups: base.join("sauvegardes"),
            documents: base.join("documents"),
            window_state: base.join("fenetre.json"),
        }
    }

    /// Premier démarrage, comme le ferait l'utilisateur.
    fn first_run(app: &mut Osteo) {
        assert!(
            matches!(app.screen, Screen::Setup(_)),
            "premier démarrage attendu"
        );
        for (field, value) in [
            (SetupField::FirstName, "Camille"),
            (SetupField::FamilyName, "Dupont"),
            (SetupField::Password, PASSWORD),
            (SetupField::Confirm, PASSWORD),
            (SetupField::CabinetName, "Cabinet Bellecour"),
            (SetupField::Street, "1 place Bellecour"),
            (SetupField::City, "Lyon"),
            (SetupField::Siret, "12345678900012"),
        ] {
            let _ = app.update(Message::Auth(AuthMessage::SetupChanged(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Auth(AuthMessage::SetupSubmit));
        assert!(
            matches!(app.screen, Screen::Main),
            "connecté après le premier démarrage"
        );
    }

    /// Une application prête : premier démarrage fait, patients fictifs chargés.
    fn app() -> Osteo {
        let mut app = Osteo::with_db(Db::open_in_memory().unwrap(), test_dirs());
        first_run(&mut app);
        let _ = app.update(Message::LoadDemo);
        app
    }

    /// Complète le profil (identifiant professionnel) : prêt à facturer.
    fn configure(app: &mut Osteo) {
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::Changed(
            ProfileField::ProfessionalId,
            "123456789".into(),
        )));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Identity)));
        let _ = app.update(Message::Navigate(Page::Patients));
    }

    fn login(app: &mut Osteo, practitioner_id: i64, password: &str) {
        let _ = app.update(Message::Auth(AuthMessage::LoginSelect(practitioner_id)));
        let _ = app.update(Message::Auth(AuthMessage::LoginPassword(password.into())));
        let _ = app.update(Message::Auth(AuthMessage::LoginSubmit));
    }

    fn type_text(app: &mut Osteo, field: TextField, value: &str) {
        for ch in value.chars() {
            let _ = app.update(Message::Editor(EditorMessage::Edit(
                field,
                Action::Edit(Edit::Insert(ch)),
            )));
        }
    }

    fn stored(app: &Osteo) -> Vec<Consultation> {
        app.db.consultations_of(app.selected.unwrap()).unwrap()
    }

    /// Clôture la consultation ouverte en « Non facturée » avec ce motif.
    fn close_not_billed(app: &mut Osteo, reason: &str) {
        let _ = app.update(Message::Editor(EditorMessage::Close));
        type_reason(app, reason);
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
    }

    /// Choisit « Non facturée » et tape le motif dans le formulaire ouvert.
    fn type_reason(app: &mut Osteo, reason: &str) {
        let _ = app.update(Message::Billing(BillingMessage::Choice(Choice::NotBilled)));
        for ch in reason.chars() {
            let _ = app.update(Message::Billing(BillingMessage::ReasonEdit(Action::Edit(
                Edit::Insert(ch),
            ))));
        }
    }

    /// Ouvre une consultation et la facture.
    fn bill_new_consultation(app: &mut Osteo) {
        // Après une connexion, aucun dossier n'est ouvert : on ouvre le premier.
        if app.selected.is_none() {
            let first = app.patients[0].id.unwrap();
            let _ = app.update(Message::PatientSelected(first));
        }
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Lombalgie".into(),
        )));
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
    }

    // ─────────────── Modèles de consultation ───────────────

    /// Supprime les modèles du praticien connecté (dont les exemples fournis
    /// à la connexion), pour partir d'une liste vide.
    fn clear_templates(app: &mut Osteo) {
        for t in app.db.templates_of(app.practitioner_id().unwrap()).unwrap() {
            app.db.delete_template(t.id.unwrap()).unwrap();
        }
        app.reload_templates();
        app.templates_form = None;
    }

    // ── Drapeaux psychosociaux et questionnaires (spec 002) ──

    fn editor_of(app: &Osteo) -> &ConsultationEditor {
        app.editor.as_ref().unwrap()
    }

    fn quest(app: &mut Osteo, message: DialogMessage) {
        let _ = app.update(Message::Questionnaire(message));
    }

    #[test]
    fn drapeaux_cocher_rien_de_notable_consigner() {
        use crate::model::flags::{ColorState, FlagColor};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let flag = |app: &mut Osteo, m: EditorMessage| {
            let _ = app.update(Message::Editor(m));
        };
        flag(&mut app, EditorMessage::PsyFlag("jaune.kinesio", true));
        assert_eq!(
            editor_of(&app).flags().state(FlagColor::Jaune),
            ColorState::Checked(1)
        );
        // « Rien de notable » décoche la couleur.
        flag(&mut app, EditorMessage::PsyNothing(FlagColor::Jaune));
        assert_eq!(
            editor_of(&app).flags().state(FlagColor::Jaune),
            ColorState::Nothing
        );
        flag(&mut app, EditorMessage::PsyFlag("jaune.kinesio", true));
        flag(&mut app, EditorMessage::PsyNothing(FlagColor::Orange));
        flag(&mut app, EditorMessage::PsyNothing(FlagColor::Noir));
        assert_eq!(editor_of(&app).flags().examined(), 3);

        flag(&mut app, EditorMessage::LogFlags);
        flag(&mut app, EditorMessage::LogFlags);
        let _ = app.update(Message::Autosave);

        let c = &stored(&app)[0];
        assert!(c.flags.checked.contains("jaune.kinesio"));
        let anamnesis = c.text(TextField::Anamnesis);
        assert_eq!(anamnesis.matches("Drapeaux psychosociaux").count(), 1);
        assert_eq!(
            anamnesis,
            "Drapeaux psychosociaux — orange : rien de notable ; jaune : peur du mouvement ; \
             bleu : non examiné ; noir : rien de notable."
        );

        // Clôturée : la carte est en lecture seule.
        close_not_billed(&mut app, "Essai");
        flag(&mut app, EditorMessage::PsyFlag("bleu.stress", true));
        assert!(!editor_of(&app).flags().is_checked("bleu.stress"));
    }

    #[test]
    fn consultation_avec_seulement_des_drapeaux_n_est_pas_supprimee() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let before = stored(&app).len();
        let _ = app.update(Message::Editor(EditorMessage::PsyFlag("noir.arret", true)));
        let _ = app.update(Message::NewConsultation);
        assert_eq!(stored(&app).len(), before + 1, "la première est gardée");
    }

    // ── Douleur (spec 013) ──

    fn pain_msg(app: &mut Osteo, m: EditorMessage) {
        let _ = app.update(Message::Editor(m));
    }

    #[test]
    fn douleur_en_noter_consigner_relire() {
        use crate::model::pain::{EnLine, Scale};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        assert!(editor_of(&app).pain().is_empty());
        assert_eq!(editor_of(&app).pain().scale, Scale::En);
        type_text(&mut app, TextField::Anamnesis, "Gêne en fin de journée.");

        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Rest, 3));
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 5));
        pain_msg(&mut app, EditorMessage::LogPain);
        assert_eq!(
            editor_of(&app).text(TextField::Anamnesis),
            "Gêne en fin de journée.\n\nDouleur : EN repos 3/10, mouvement 5/10."
        );

        // Re-clic : la valeur est retirée ; consigner remplace la ligne.
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 5));
        pain_msg(&mut app, EditorMessage::LogPain);
        pain_msg(&mut app, EditorMessage::LogPain);
        let anamnesis = editor_of(&app).text(TextField::Anamnesis);
        assert_eq!(anamnesis.matches("Douleur : ").count(), 1);
        assert_eq!(
            anamnesis,
            "Gêne en fin de journée.\n\nDouleur : EN repos 3/10."
        );

        // Enregistrée avec la consultation, retrouvée à la réouverture.
        let _ = app.update(Message::Autosave);
        let id = editor_of(&app).id().unwrap();
        let c = stored(&app).into_iter().find(|c| c.id == Some(id)).unwrap();
        assert_eq!((c.pain.rest, c.pain.movement), (Some(3), None));
        app.open_consultation(id);
        assert_eq!(editor_of(&app).pain().rest, Some(3));

        // Clôturée : lecture seule.
        close_not_billed(&mut app, "Essai");
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Rest, 8));
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 2));
        assert_eq!(
            (editor_of(&app).pain().rest, editor_of(&app).pain().movement),
            (Some(3), None)
        );
    }

    #[test]
    fn douleur_seule_la_consultation_est_gardee() {
        use crate::model::pain::EnLine;
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let before = stored(&app).len();
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Rest, 2));
        let _ = app.update(Message::NewConsultation);
        assert_eq!(stored(&app).len(), before + 1, "la première est gardée");
    }

    #[test]
    fn douleur_evs_sans_chiffre_et_en_conservee() {
        use crate::model::pain::{EnLine, Scale, Verbal};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Rest, 3));
        pain_msg(&mut app, EditorMessage::PainScale(Scale::Evs));
        pain_msg(&mut app, EditorMessage::PainVerbal(Verbal::Moderee));
        assert_eq!(editor_of(&app).pain().rest, Some(3), "rien n'est effacé");
        pain_msg(&mut app, EditorMessage::LogPain);
        assert_eq!(
            editor_of(&app).text(TextField::Anamnesis),
            "Douleur : EN repos 3/10 ; EVS modérée."
        );

        // Les mots seuls : aucun chiffre nulle part.
        pain_msg(&mut app, EditorMessage::PainScale(Scale::En));
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Rest, 3));
        pain_msg(&mut app, EditorMessage::PainVerbal(Verbal::Moderee));
        pain_msg(&mut app, EditorMessage::PainVerbal(Verbal::Intense));
        pain_msg(&mut app, EditorMessage::LogPain);
        let anamnesis = editor_of(&app).text(TextField::Anamnesis);
        assert_eq!(anamnesis, "Douleur : EVS intense.");
        let summary = crate::model::pain::summary(editor_of(&app).pain());
        assert!(!summary.chars().any(|c| c.is_ascii_digit()), "{summary}");
    }

    #[test]
    fn douleur_seance_precedente_et_onglet_herite() {
        use crate::model::pain::{EnLine, Scale, Verbal};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        assert!(editor_of(&app).previous_pain.is_none());
        assert!(!editor_of(&app).has_previous_session);
        assert!(editor_of(&app).patient_months.is_some());
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 7));
        close_not_billed(&mut app, "Essai");

        let _ = app.update(Message::NewConsultation);
        let e = editor_of(&app);
        assert!(e.has_previous_session);
        assert_eq!(e.previous_pain.as_ref().unwrap().pain.movement, Some(7));
        assert_eq!(e.pain().scale, Scale::En);
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 4));
        let e = crate::model::pain::en_evolution(7, 4);
        assert_eq!(e.delta, -3);

        // Une séance notée en mots : la suivante s'ouvre sur l'EVS.
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 4));
        pain_msg(&mut app, EditorMessage::PainScale(Scale::Evs));
        pain_msg(&mut app, EditorMessage::PainVerbal(Verbal::Intense));
        close_not_billed(&mut app, "Essai");
        let _ = app.update(Message::NewConsultation);
        let e = editor_of(&app);
        assert_eq!(
            e.previous_pain.as_ref().unwrap().pain.verbal,
            Some(Verbal::Intense)
        );
        assert_eq!(e.pain().scale, Scale::Evs);
    }

    #[test]
    fn douleur_impression_de_changement() {
        use crate::model::pain::{Change, EnLine};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        // Pas de séance antérieure : le message est accepté mais la carte
        // ne propose pas la question ; on vérifie la condition d'affichage.
        assert!(!editor_of(&app).has_previous_session);
        type_text(&mut app, TextField::Anamnesis, "Première séance.");
        close_not_billed(&mut app, "Essai");

        let _ = app.update(Message::NewConsultation);
        assert!(editor_of(&app).has_previous_session);
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 4));
        pain_msg(
            &mut app,
            EditorMessage::PainChange(Change::NettementAmeliore),
        );
        pain_msg(&mut app, EditorMessage::LogPain);
        assert_eq!(
            editor_of(&app).text(TextField::Anamnesis),
            "Douleur : EN mouvement 4/10. Impression de changement : nettement amélioré."
        );
        pain_msg(&mut app, EditorMessage::PainEn(EnLine::Movement, 4));
        pain_msg(
            &mut app,
            EditorMessage::PainChange(Change::NettementAmeliore),
        );
        pain_msg(&mut app, EditorMessage::PainChange(Change::Inchange));
        pain_msg(&mut app, EditorMessage::LogPain);
        assert_eq!(
            editor_of(&app).text(TextField::Anamnesis),
            "Douleur : impression de changement : inchangé."
        );
    }

    // ── Tests cliniques (spec 010) ──

    fn tests_msg(app: &mut Osteo, m: EditorMessage) {
        let _ = app.update(Message::Editor(m));
    }

    #[test]
    fn tests_cliniques_noter_enregistrer_relire() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        // Chaque côté a ses boutons ; un test sans côté aussi.
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slump", Side::Right, Outcome::Positive),
        );
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slr", Side::Right, Outcome::Positive),
        );
        // Les deux côtés, avec des résultats différents.
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slr", Side::Left, Outcome::Negative),
        );
        // Reclic : efface (gauche seulement).
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slr", Side::Left, Outcome::Negative),
        );
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("cslr", Side::Right, Outcome::Negative),
        );
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("cslr", Side::Left, Outcome::Negative),
        );
        // Neurologique : force L5 droite 5 puis 4.
        tests_msg(&mut app, EditorMessage::TestRegion("neuro-mi"));
        tests_msg(&mut app, EditorMessage::TestGrade("l5-force", Side::Right));
        tests_msg(&mut app, EditorMessage::TestGrade("l5-force", Side::Right));
        let _ = app.update(Message::Autosave);

        let c = &stored(&app)[0];
        assert_eq!(c.clinical.regions, ["lombaire", "neuro-mi"]);
        assert_eq!(c.clinical.results_of("slr").count(), 1);
        assert_eq!(c.clinical.results_of("cslr").count(), 2);
        assert_eq!(
            c.text(TextField::Examination),
            "Tests cliniques :\n\
             Lombaire\n\
             • Lasègue : + D\n\
             • Lasègue croisé : − D, − G\n\
             • Slump : + D\n\
             Neuro membre inf.\n\
             • Force L5 (extension de l'hallux, marche sur les talons) : 4/5 D\n\
             → Radiculopathie lombaire : probable (≈ 68 %, indicatif)"
        );

        // Région décochée : le résultat reste.
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        assert!(editor_of(&app).clinical().is_noted("slump"));

        // Clôturée : lecture seule.
        close_not_billed(&mut app, "Essai");
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slump", Side::None, Outcome::Negative),
        );
        tests_msg(&mut app, EditorMessage::TestRegion("genou"));
        let exam = editor_of(&app).clinical();
        assert_eq!(exam.effective("slump"), Some(Outcome::Positive));
        assert!(!exam.has_region("genou"));
    }

    #[test]
    fn tests_cliniques_le_texte_du_praticien_est_respecte() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Examination, "Flexion limitée.");
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slump", Side::None, Outcome::Negative),
        );
        let exam = editor_of(&app).text(TextField::Examination);
        assert!(
            exam.starts_with("Flexion limitée.\n\nTests cliniques :\nLombaire\n• Slump : −\n"),
            "{exam}"
        );

        // Le praticien retouche la ligne : Osteo n'y touche plus.
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::DocumentEnd),
        )));
        type_text(&mut app, TextField::Examination, " Net.");
        let edited = editor_of(&app).text(TextField::Examination);
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slr", Side::None, Outcome::Negative),
        );
        assert_eq!(editor_of(&app).text(TextField::Examination), edited);
        assert!(editor_of(&app).tests_log_manual());

        // Le bouton réécrit la ligne, sans toucher au reste.
        tests_msg(&mut app, EditorMessage::TestsRewriteLog);
        let exam = editor_of(&app).text(TextField::Examination);
        assert!(
            exam.starts_with(
                "Flexion limitée.\n\nTests cliniques :\nLombaire\n• Lasègue : −\n• Slump : −\n"
            ),
            "{exam}"
        );
        assert!(!editor_of(&app).tests_log_manual());
    }

    #[test]
    fn tests_cliniques_a_priori_modifiable() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slr", Side::None, Outcome::Positive),
        );
        tests_msg(
            &mut app,
            EditorMessage::TestPriorEdit("radiculopathie-lombaire"),
        );
        tests_msg(&mut app, EditorMessage::TestPriorInput("5a0".into()));
        tests_msg(&mut app, EditorMessage::TestPriorSubmit);
        assert_eq!(
            editor_of(&app).clinical().priors["radiculopathie-lombaire"],
            50
        );
        assert!(
            editor_of(&app)
                .text(TextField::Examination)
                .contains("≈ 55 %")
        );
        // Hors bornes : refusé, valeur gardée.
        tests_msg(
            &mut app,
            EditorMessage::TestPriorEdit("radiculopathie-lombaire"),
        );
        tests_msg(&mut app, EditorMessage::TestPriorInput("0".into()));
        tests_msg(&mut app, EditorMessage::TestPriorSubmit);
        assert_eq!(
            editor_of(&app).clinical().priors["radiculopathie-lombaire"],
            50
        );
        tests_msg(
            &mut app,
            EditorMessage::TestPriorReset("radiculopathie-lombaire"),
        );
        assert!(editor_of(&app).clinical().priors.is_empty());
    }

    #[test]
    fn tests_cliniques_fiche_d_un_test() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        // Échap ferme sans rien noter.
        tests_msg(&mut app, EditorMessage::OpenTestSheet("slump"));
        assert!(app.test_sheet.is_some());
        let _ = app.update(Message::Escape);
        assert!(app.test_sheet.is_none());
        assert!(!editor_of(&app).clinical().is_noted("slump"));

        tests_msg(&mut app, EditorMessage::OpenTestSheet("slr"));
        for m in [
            SheetMessage::Outcome(Outcome::Positive),
            SheetMessage::Side(Side::Right),
            SheetMessage::Pain(true),
            SheetMessage::Note("à 40°".into()),
            SheetMessage::Save,
        ] {
            let _ = app.update(Message::TestSheet(m));
        }
        assert!(app.test_sheet.is_none());
        let r = &editor_of(&app).clinical().results[0];
        assert_eq!(
            (r.test.as_str(), r.side, r.reproduces_pain),
            ("slr", Side::Right, true)
        );
        let exam = editor_of(&app).text(TextField::Examination);
        assert!(
            exam.contains("• Lasègue : + D (douleur reproduite) à 40°"),
            "{exam}"
        );

        // Clôturée : la fiche se consulte, sans noter.
        close_not_billed(&mut app, "Essai");
        tests_msg(&mut app, EditorMessage::OpenTestSheet("slump"));
        let _ = app.update(Message::TestSheet(SheetMessage::Outcome(Outcome::Positive)));
        let _ = app.update(Message::TestSheet(SheetMessage::Save));
        assert!(!editor_of(&app).clinical().is_noted("slump"));
    }

    #[test]
    fn tests_cliniques_saisie_slash() {
        use crate::model::clinical::{Outcome, Side};
        use crate::ui::consultation_editor::CommandKey;
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Examination, "Flexion limitée.\n/sl");
        let state = editor_of(&app).command.clone().unwrap();
        assert_eq!(state.matches[0].keyword(), "slump");
        // Entrée complète le nom, puis la commande se tape et se valide.
        tests_msg(&mut app, EditorMessage::Command(CommandKey::Accept));
        assert!(
            editor_of(&app)
                .text(TextField::Examination)
                .ends_with("/slump ")
        );
        type_text(&mut app, TextField::Examination, "+d! à 40°");
        assert!(editor_of(&app).command.as_ref().unwrap().complete);
        tests_msg(&mut app, EditorMessage::Command(CommandKey::Accept));
        let editor = editor_of(&app);
        assert!(editor.command.is_none());
        let exam = editor.text(TextField::Examination);
        assert!(!exam.contains("/slump"), "{exam}");
        assert!(
            exam.starts_with(
                "Flexion limitée.\n\nTests cliniques :\nLombaire\n\
             • Slump : + D (douleur reproduite) à 40°"
            ),
            "{exam}"
        );
        let r = &editor.clinical().results[0];
        assert_eq!((r.outcome, r.side), (Outcome::Positive, Side::Right));
        assert!(editor.clinical().has_region("lombaire"));

        // Un groupe d'un coup, au début d'une ligne.
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::DocumentStart),
        )));
        type_text(&mut app, TextField::Examination, "/laslett +-+.\n");
        // Le retour à la ligne a fermé la liste sans valider : on revient sur la commande.
        assert!(editor_of(&app).command.is_none());
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::Left),
        )));
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::Right),
        )));
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::Up),
        )));
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::End),
        )));
        assert!(editor_of(&app).command.as_ref().is_some_and(|c| c.complete));
        tests_msg(&mut app, EditorMessage::Command(CommandKey::Accept));
        let exam = editor_of(&app).clinical();
        assert_eq!(exam.effective("thigh-thrust"), Some(Outcome::Positive));
        assert_eq!(exam.effective("si-distraction"), Some(Outcome::Negative));
        assert_eq!(exam.effective("gaenslen"), Some(Outcome::Positive));
        assert!(!exam.is_noted("si-compression"));
        assert!(
            !editor_of(&app)
                .text(TextField::Examination)
                .contains("/laslett")
        );
    }

    #[test]
    fn tests_cliniques_saisie_slash_sans_effet_ailleurs() {
        use crate::ui::consultation_editor::CommandKey;
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        // Une date n'ouvre rien.
        type_text(&mut app, TextField::Examination, "Revu le 12/05");
        assert!(editor_of(&app).command.is_none());
        // Échap ferme sans rien changer ; la liste ne se rouvre pas sur ce jeton.
        type_text(&mut app, TextField::Examination, " /zzz +");
        assert!(editor_of(&app).command.as_ref().unwrap().matches.is_empty());
        tests_msg(&mut app, EditorMessage::Command(CommandKey::Accept));
        assert_eq!(
            editor_of(&app).text(TextField::Examination),
            "Revu le 12/05 /zzz +"
        );
        tests_msg(&mut app, EditorMessage::Command(CommandKey::Close));
        type_text(&mut app, TextField::Examination, "+");
        assert!(editor_of(&app).command.is_none());
        assert!(editor_of(&app).clinical().is_empty());
        // Dans un autre champ, rien.
        type_text(&mut app, TextField::Anamnesis, "/slump +");
        assert!(editor_of(&app).command.is_none());
    }

    #[test]
    fn tests_cliniques_la_derniere_fois() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slump", Side::Right, Outcome::Positive),
        );
        close_not_billed(&mut app, "Essai");
        let _ = app.update(Message::NewConsultation);
        let previous = &editor_of(&app).previous_tests;
        assert_eq!(previous["slump"][0].side, Side::Right);
        assert!(!previous.contains_key("slr"));
    }

    #[test]
    fn tests_cliniques_hypotheses() {
        use crate::model::clinical::{Outcome, Side, keywords, reasoning};
        use crate::ui::consultation_editor::TestsTab;
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(
            &mut app,
            TextField::Anamnesis,
            "Douleur jusqu'au mollet, aggravée à la toux.",
        );
        tests_msg(&mut app, EditorMessage::TestsTab(TestsTab::Hypotheses));
        assert_eq!(editor_of(&app).tests_tab, TestsTab::Hypotheses);
        let editor = editor_of(&app);
        let found = keywords::suggestions(&editor.text(TextField::Anamnesis), editor.clinical());
        assert_eq!(found[0].hypothesis.code, "radiculopathie-lombaire");

        // Ajouter : la région est cochée, la saisie est partagée avec la grille.
        tests_msg(
            &mut app,
            EditorMessage::HypothesisAdd("radiculopathie-lombaire"),
        );
        assert!(editor_of(&app).clinical().has_region("lombaire"));
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("slump", Side::Right, Outcome::Positive),
        );
        tests_msg(&mut app, EditorMessage::TestsTab(TestsTab::Grid));
        assert!(editor_of(&app).clinical().is_noted("slump"));

        // Retirer : elle ne revient pas, même si la région reste cochée.
        tests_msg(
            &mut app,
            EditorMessage::HypothesisDismiss("radiculopathie-lombaire"),
        );
        let exam = editor_of(&app).clinical();
        assert!(
            reasoning::conclusions(exam)
                .iter()
                .all(|c| c.hypothesis.code != "radiculopathie-lombaire")
        );
        assert!(keywords::suggestions("mollet", exam).is_empty());
        // Le bloc de l'examen n'a plus sa conclusion.
        assert!(
            !editor_of(&app)
                .text(TextField::Examination)
                .contains("→ Radiculopathie")
        );
    }

    #[test]
    fn tests_cliniques_au_clavier() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        // Le dossier du patient, onglet Consultations, comme à l'écran.
        let id = app.selected.unwrap();
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::PatientSelected(id));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        assert!(app.consultation_shown());
        tests_msg(&mut app, EditorMessage::TestRegion("lombaire"));
        // ↓ : première ligne (Lasègue), ↓ : Lasègue croisé, ↑ : Lasègue.
        let _ = app.update(Message::SearchMove(1));
        let _ = app.update(Message::SearchMove(1));
        let _ = app.update(Message::SearchMove(-1));
        let _ = app.update(Message::TestKey(TestKey::Side(Side::Left)));
        let _ = app.update(Message::TestKey(TestKey::Outcome(Outcome::Positive)));
        let exam = editor_of(&app).clinical();
        assert_eq!(exam.results[0].test, "slr");
        assert_eq!(exam.results[0].side, Side::Left);
        let _ = app.update(Message::TestKey(TestKey::Clear));
        assert!(!editor_of(&app).clinical().is_noted("slr"));
        // Bornes : on ne sort pas de la liste.
        for _ in 0..10 {
            let _ = app.update(Message::SearchMove(1));
        }
        assert_eq!(editor_of(&app).tests_cursor, Some("kemp"));

        // Dans la recherche de patients, ↑ / ↓ gardent leur rôle.
        let _ = app.update(Message::OpenPatientSearch);
        let _ = app.update(Message::SearchMove(1));
        assert_eq!(editor_of(&app).tests_cursor, Some("kemp"));
    }

    #[test]
    fn questionnaire_saisie_enregistrement_et_suivi() {
        use crate::model::questionnaire::Mode;
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let first = editor_of(&app).id().unwrap();

        // Annuler n'écrit rien.
        let _ = app.update(Message::Editor(EditorMessage::OpenQuestionnaire("tsk")));
        assert!(app.questionnaire_dialog.is_some());
        quest(&mut app, DialogMessage::Cancel);
        assert!(app.questionnaire_dialog.is_none());
        assert!(app.db.questionnaire_results_of(first).unwrap().is_empty());

        // Incomplet : la fenêtre reste ouverte.
        let _ = app.update(Message::Editor(EditorMessage::OpenQuestionnaire("tsk")));
        quest(&mut app, DialogMessage::Answer(0, 2));
        quest(&mut app, DialogMessage::Save);
        assert!(app.questionnaire_dialog.is_some());
        // Tout « Plutôt d'accord » (3) : 47 / 68.
        for i in 0..17 {
            quest(&mut app, DialogMessage::Answer(i, 2));
        }
        quest(&mut app, DialogMessage::Save);
        assert!(app.questionnaire_dialog.is_none());
        let saved = app.db.questionnaire_results_of(first).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(
            (saved[0].label.as_str(), saved[0].mode),
            ("47 / 68", Mode::Patient)
        );
        assert_eq!(saved[0].answers.as_ref().map(Vec::len), Some(17));
        assert_eq!(editor_of(&app).results.len(), 1, "affiché dans la séance");

        // Consigner deux fois : une seule ligne dans l'examen.
        let _ = app.update(Message::Editor(EditorMessage::LogQuestionnaires));
        let _ = app.update(Message::Editor(EditorMessage::LogQuestionnaires));
        let _ = app.update(Message::Autosave);
        assert_eq!(
            stored(&app)[0].text(TextField::Examination),
            "Questionnaires : TSK 47 / 68 (kinésiophobie élevée)."
        );

        // Séance suivante : la passation précédente est connue.
        close_not_billed(&mut app, "Essai");
        let _ = app.update(Message::Editor(EditorMessage::OpenQuestionnaire("dn4")));
        assert!(
            app.questionnaire_dialog.is_none(),
            "clôturée : pas de saisie"
        );
        let _ = app.update(Message::NewConsultation);
        let second = editor_of(&app).id().unwrap();
        assert_ne!(first, second);
        assert_eq!(editor_of(&app).previous["tsk"].result.scores, [47]);
        assert!(editor_of(&app).results.is_empty());

        // Score seul, puis « Refaire » : remplacé.
        let _ = app.update(Message::Editor(EditorMessage::OpenQuestionnaire("tsk")));
        quest(&mut app, DialogMessage::Mode(Mode::Score));
        quest(&mut app, DialogMessage::Quick(0, "40".into()));
        quest(&mut app, DialogMessage::Save);
        let _ = app.update(Message::Editor(EditorMessage::OpenQuestionnaire("tsk")));
        quest(&mut app, DialogMessage::Mode(Mode::Score));
        quest(&mut app, DialogMessage::Quick(0, "36".into()));
        quest(&mut app, DialogMessage::Save);
        let saved = app.db.questionnaire_results_of(second).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].scores, [36]);
        assert_eq!(saved[0].summary, "Kinésiophobie faible");
    }

    #[test]
    fn questionnaires_du_modele_applique() {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let mut t = app.db.templates_of(app.practitioner_id().unwrap()).unwrap()[0].clone();
        assert_eq!(t.id, Some(id));
        t.body.add_questionnaire("tsk");
        app.db.update_template(&t).unwrap();
        app.reload_templates();

        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        let applied = editor_of(&app).applied_template().unwrap();
        assert_eq!(applied.questionnaires, ["tsk"]);
        let _ = app.update(Message::Editor(EditorMessage::RemoveTemplate));
        assert!(editor_of(&app).applied_template().is_none());
    }

    #[test]
    fn page_modeles_ajoute_un_questionnaire() {
        use crate::model::questionnaire::by_code;
        use crate::ui::templates_view::Choice;
        let mut app = app();
        add_lombalgie(&mut app);
        let _ = app.update(Message::Navigate(Page::Templates));
        let tpl = |app: &mut Osteo, m: TemplatesMessage| {
            let _ = app.update(Message::Templates(m));
        };
        let tsk = Choice(by_code("tsk").unwrap());
        tpl(&mut app, TemplatesMessage::AddQuestionnaire(tsk));
        tpl(&mut app, TemplatesMessage::AddQuestionnaire(tsk));
        tpl(
            &mut app,
            TemplatesMessage::AddQuestionnaire(Choice(by_code("dn4").unwrap())),
        );
        tpl(&mut app, TemplatesMessage::RemoveQuestionnaire("dn4"));
        tpl(&mut app, TemplatesMessage::Save);
        let saved = &app.db.templates_of(app.practitioner_id().unwrap()).unwrap()[0];
        assert_eq!(saved.body.questionnaires, ["tsk"]);
    }

    #[test]
    fn regions_de_tests_du_modele_applique() {
        use crate::model::clinical::{Outcome, Side};
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let mut t = app.db.templates_of(app.practitioner_id().unwrap()).unwrap()[0].clone();
        t.body.toggle_region("lombaire");
        t.body.toggle_region("neuro-mi");
        app.db.update_template(&t).unwrap();
        app.reload_templates();

        let _ = app.update(Message::NewConsultation);
        tests_msg(&mut app, EditorMessage::TestRegion("genou"));
        tests_msg(
            &mut app,
            EditorMessage::TestOutcome("lachman", Side::Right, Outcome::Positive),
        );
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        let exam = editor_of(&app).clinical();
        // Union : les régions déjà cochées restent, rien n'est perdu.
        assert_eq!(exam.regions, ["genou", "lombaire", "neuro-mi"]);
        assert!(exam.is_noted("lachman"));
    }

    #[test]
    fn page_modeles_coche_des_regions_de_tests() {
        let mut app = app();
        add_lombalgie(&mut app);
        let _ = app.update(Message::Navigate(Page::Templates));
        for m in [
            TemplatesMessage::ToggleRegion("epaule"),
            TemplatesMessage::ToggleRegion("cervical"),
            TemplatesMessage::ToggleRegion("epaule"),
            TemplatesMessage::Save,
        ] {
            let _ = app.update(Message::Templates(m));
        }
        let saved = &app.db.templates_of(app.practitioner_id().unwrap()).unwrap()[0];
        assert_eq!(saved.body.regions, ["cervical"]);
    }

    /// Enregistre un modèle « Lombalgie » actif pour le praticien connecté
    /// (seul modèle) et le recharge dans l'application. Renvoie son numéro.
    fn add_lombalgie(app: &mut Osteo) -> i64 {
        use crate::model::template::{Level, RedFlag};
        clear_templates(app);
        let mut t = Template::new(app.practitioner_id().unwrap(), "Lombalgie");
        t.active = true;
        t.body.add_keyword("lumbago").unwrap();
        t.body.add_keyword("tour de rein").unwrap();
        t.body.set_text(TextField::Anamnesis, "Début : …".into());
        t.body
            .set_text(TextField::Examination, "Lasègue : …".into());
        t.body
            .set_text(TextField::Conclusion, "Rester actif.".into());
        t.body.flags = vec![
            RedFlag::new("Queue de cheval", Level::Urgent),
            RedFlag::new("Fièvre", Level::Medical),
        ];
        let id = app.db.insert_template(&t).unwrap();
        app.reload_templates();
        id
    }

    fn suggested(app: &Osteo) -> Vec<String> {
        let birth = app.selected_patient().map(|p| p.birth_date);
        app.editor
            .as_ref()
            .unwrap()
            .suggestions(&app.templates, birth)
            .into_iter()
            .map(|s| s.name)
            .collect()
    }

    fn set_reason(app: &mut Osteo, reason: &str) {
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(reason.into())));
    }

    #[test]
    fn modele_propose_puis_applique_sans_ecraser() {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Conclusion, "Revoir dans 15 jours");

        set_reason(&mut app, "Entorse cheville");
        assert!(suggested(&app).is_empty());
        set_reason(&mut app, "Lumbago depuis hier");
        assert_eq!(suggested(&app), ["Lombalgie"]);

        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        assert!(suggested(&app).is_empty(), "plus proposé une fois appliqué");
        let _ = app.update(Message::Autosave);

        let c = &stored(&app)[0];
        assert_eq!(c.text(TextField::Anamnesis), "Début : …");
        assert_eq!(c.text(TextField::Examination), "Lasègue : …");
        assert_eq!(c.text(TextField::Conclusion), "Revoir dans 15 jours");
        let applied = c.template.as_ref().unwrap();
        assert_eq!(applied.name, "Lombalgie");
        assert_eq!(applied.template_id, Some(id));
        assert_eq!(applied.flags.len(), 2);
    }

    #[test]
    fn entree_dans_le_motif_applique_le_modele_seul() {
        let mut app = app();
        add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Tour de reins");
        let _ = app.update(Message::Editor(EditorMessage::ReasonSubmitted));
        let editor = app.editor.as_ref().unwrap();
        assert_eq!(editor.applied_template().unwrap().name, "Lombalgie");
        assert_eq!(
            editor.consultation().text(TextField::Anamnesis),
            "Début : …"
        );
    }

    /// Le patient sélectionné devient un nourrisson de six semaines (en
    /// mémoire seulement : seule la suggestion en dépend).
    fn make_infant(app: &mut Osteo) {
        let id = app.selected.unwrap();
        let six_weeks = chrono::Local::now().date_naive() - chrono::Days::new(42);
        let patient = app.patients.iter_mut().find(|p| p.id == Some(id)).unwrap();
        patient.birth_date = six_weeks;
    }

    #[test]
    fn nourrisson_propose_par_l_age_et_applique_par_entree() {
        let mut app = app();
        clear_templates(&mut app);
        let mut t = Template::new(app.practitioner_id().unwrap(), "Nourrisson");
        t.active = true;
        t.body.add_keyword("bébé").unwrap();
        t.body.max_age_months = Some(24);
        t.body
            .set_text(TextField::Anamnesis, "Accouchement : …".into());
        app.db.insert_template(&t).unwrap();
        app.reload_templates();
        let _ = app.update(Message::NewConsultation);

        // Patient adulte, motif sans mot-clé : rien.
        set_reason(&mut app, "Tourne la tête d'un seul côté");
        assert!(suggested(&app).is_empty());

        make_infant(&mut app);
        assert_eq!(suggested(&app), ["Nourrisson"]);
        let _ = app.update(Message::Editor(EditorMessage::ReasonSubmitted));
        let editor = app.editor.as_ref().unwrap();
        assert_eq!(editor.applied_template().unwrap().name, "Nourrisson");
        assert_eq!(
            editor.consultation().text(TextField::Anamnesis),
            "Accouchement : …"
        );
    }

    #[test]
    fn modele_ignore_pour_la_consultation() {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::IgnoreTemplate(id)));
        assert!(suggested(&app).is_empty());
        set_reason(&mut app, "Lumbago aigu");
        assert!(suggested(&app).is_empty(), "toujours ignoré");
        // Entrée n'applique rien non plus.
        let _ = app.update(Message::Editor(EditorMessage::ReasonSubmitted));
        assert!(app.editor.as_ref().unwrap().applied_template().is_none());
    }

    #[test]
    fn retirer_le_modele_garde_les_champs_modifies() {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        // Le praticien complète l'examen (curseur en fin de texte).
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Examination,
            Action::Move(iced::widget::text_editor::Motion::DocumentEnd),
        )));
        type_text(&mut app, TextField::Examination, " négatif");

        let _ = app.update(Message::Editor(EditorMessage::RemoveTemplate));
        let _ = app.update(Message::Autosave);
        let c = &stored(&app)[0];
        assert_eq!(c.text(TextField::Anamnesis), "");
        assert_eq!(c.text(TextField::Conclusion), "");
        assert_eq!(c.text(TextField::Examination), "Lasègue : … négatif");
        assert!(c.template.is_none());
        assert_eq!(suggested(&app), ["Lombalgie"], "de nouveau proposé");
    }

    #[test]
    fn aucun_modele_propose_sur_une_consultation_cloturee() {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        close_not_billed(&mut app, "Séance offerte");
        assert!(app.editor.as_ref().unwrap().is_closed());
        assert!(suggested(&app).is_empty());
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        assert!(app.editor.as_ref().unwrap().applied_template().is_none());
    }

    #[test]
    fn modele_retrouve_apres_changement_de_patient() {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let patient = app.selected.unwrap();
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));

        let other = app
            .patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&p| p != patient)
            .unwrap();
        let _ = app.update(Message::PatientSelected(other));
        let _ = app.update(Message::PatientSelected(patient));
        let editor = app.editor.as_ref().unwrap();
        assert_eq!(editor.applied_template().unwrap().name, "Lombalgie");
    }

    /// Une consultation avec le modèle « Lombalgie » appliqué.
    fn with_flags() -> Osteo {
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        app
    }

    fn answer(app: &mut Osteo, i: usize, a: crate::model::template::Answer) {
        let _ = app.update(Message::Editor(EditorMessage::Answer(i, a)));
    }

    fn verdict_of(app: &Osteo) -> crate::model::template::Verdict {
        let t = app.editor.as_ref().unwrap().applied_template().unwrap();
        crate::model::template::verdict(&t.flags, &t.answers)
    }

    #[test]
    fn drapeaux_rouges_conduite_a_tenir() {
        use crate::model::template::{Answer::*, Verdict};
        let mut app = with_flags();
        assert_eq!(verdict_of(&app), Verdict::Pending(2));
        answer(&mut app, 0, No);
        answer(&mut app, 1, No);
        assert_eq!(verdict_of(&app), Verdict::Clear);
        answer(&mut app, 1, Yes);
        assert_eq!(verdict_of(&app), Verdict::Medical);
        answer(&mut app, 0, Yes);
        assert_eq!(verdict_of(&app), Verdict::Urgent);
        // Recliquer « Oui » revient à « sans réponse ».
        answer(&mut app, 0, Yes);
        answer(&mut app, 1, Yes);
        assert_eq!(verdict_of(&app), Verdict::Pending(2));
    }

    #[test]
    fn consigner_deux_fois_une_seule_ligne() {
        use crate::model::template::Answer::*;
        let mut app = with_flags();
        // Des points à vérifier : seule la ligne psychosociale est écrite.
        let _ = app.update(Message::Editor(EditorMessage::LogFlags));
        let anamnesis = |app: &Osteo| {
            app.editor
                .as_ref()
                .unwrap()
                .consultation()
                .text(TextField::Anamnesis)
                .to_string()
        };
        assert_eq!(
            anamnesis(&app),
            "Début : …\n\nDrapeaux psychosociaux — orange : non examiné ; jaune : non examiné ; \
             bleu : non examiné ; noir : non examiné."
        );

        answer(&mut app, 0, No);
        answer(&mut app, 1, No);
        let _ = app.update(Message::Editor(EditorMessage::LogFlags));
        answer(&mut app, 1, Yes);
        let _ = app.update(Message::Editor(EditorMessage::LogFlags));
        let text = anamnesis(&app);
        assert_eq!(text.matches("Drapeaux rouges recherchés").count(), 1);
        assert_eq!(text.matches("Drapeaux psychosociaux").count(), 1);
        assert!(text.contains("\n\nDrapeaux rouges recherchés (2) le "));
        assert!(text.contains(": présents — Fièvre. Avis médical avant de traiter."));
    }

    // ── Drapeaux rouges dans la carte « Drapeaux » (spec 011) ──

    fn alert_of(app: &Osteo) -> Option<crate::model::template::Verdict> {
        let editor = editor_of(app);
        crate::model::template::red_alert(editor.applied_template(), editor.flags())
    }

    #[test]
    fn alerte_drapeau_rouge_et_groupe_rouge() {
        use crate::model::template::{Answer::*, Verdict};
        let mut app = with_flags();
        // Rien de présent : pas d'alerte, rouge non examiné.
        assert_eq!(alert_of(&app), None);
        assert!(!editor_of(&app).red_examined());
        answer(&mut app, 1, Yes);
        assert_eq!(alert_of(&app), Some(Verdict::Medical));
        answer(&mut app, 0, Yes);
        assert_eq!(alert_of(&app), Some(Verdict::Urgent));
        // L'alerte déplie le groupe Rouge (replié par défaut).
        assert!(!editor_of(&app).group_open("rouge"));
        let _ = app.update(Message::Editor(EditorMessage::RevealRedFlags));
        assert!(editor_of(&app).group_open("rouge"));
        // Un second clic ne le replie pas.
        let _ = app.update(Message::Editor(EditorMessage::RevealRedFlags));
        assert!(editor_of(&app).group_open("rouge"));
        // Tout à « Non » : plus d'alerte, et le rouge compte comme examiné.
        answer(&mut app, 0, Yes);
        answer(&mut app, 0, No);
        answer(&mut app, 1, No);
        assert_eq!(alert_of(&app), None);
        assert!(editor_of(&app).red_examined());
        assert_eq!(editor_of(&app).colors_examined(), 1);
    }

    #[test]
    fn signe_general_garde_apres_application_du_modele() {
        use crate::model::template::{Answer::*, Verdict};
        let mut app = app();
        let id = add_lombalgie(&mut app);
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        let _ = app.update(Message::Editor(EditorMessage::PsyFlag(
            "rouge.cancer",
            true,
        )));
        assert_eq!(alert_of(&app), Some(Verdict::Medical));
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        // La coche reste, et l'alerte avec elle, même modèle tout à « Non ».
        assert!(editor_of(&app).flags().red.contains("rouge.cancer"));
        answer(&mut app, 0, No);
        answer(&mut app, 1, No);
        assert_eq!(alert_of(&app), Some(Verdict::Medical));
        let _ = app.update(Message::Editor(EditorMessage::LogFlags));
        let anamnesis = editor_of(&app).text(TextField::Anamnesis);
        assert!(
            anamnesis.contains(": présents — Antécédent de cancer. Avis médical avant de traiter.")
        );
    }

    #[test]
    fn liste_generale_consignee_sans_modele() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::RedNothing));
        let _ = app.update(Message::Editor(EditorMessage::LogFlags));
        let _ = app.update(Message::Editor(EditorMessage::LogFlags));
        let anamnesis = editor_of(&app).text(TextField::Anamnesis);
        let today = Local::now().date_naive().format("%d/%m/%Y");
        assert_eq!(anamnesis.matches("Drapeaux rouges recherchés").count(), 1);
        assert!(anamnesis.starts_with(&format!(
            "Drapeaux rouges recherchés (5) le {today} : aucun.\n\nDrapeaux psychosociaux"
        )));
    }

    #[test]
    fn reponses_retrouvees_et_figees_une_fois_cloturee() {
        use crate::model::template::{Answer::*, Verdict};
        let mut app = with_flags();
        answer(&mut app, 0, No);
        let _ = app.update(Message::Autosave);
        let id = stored(&app)[0].id.unwrap();

        // Fermer (changer de patient) puis rouvrir la consultation.
        let patient = app.selected.unwrap();
        let other = app
            .patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&p| p != patient)
            .unwrap();
        let _ = app.update(Message::PatientSelected(other));
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::ConsultationSelected(id));
        assert_eq!(verdict_of(&app), Verdict::Pending(1));

        answer(&mut app, 1, No);
        close_not_billed(&mut app, "Séance offerte");
        assert_eq!(verdict_of(&app), Verdict::Clear);
        answer(&mut app, 0, Yes);
        assert_eq!(verdict_of(&app), Verdict::Clear, "clôturée : lecture seule");
        let t = stored(&app)[0].template.clone().unwrap();
        assert_eq!(t.answers, [No, No]);
    }

    fn tpl(app: &mut Osteo, message: TemplatesMessage) {
        let _ = app.update(Message::Templates(message));
    }

    /// Crée « Dorsalgie » par la page Modèles, comme l'utilisateur.
    fn create_dorsalgie(app: &mut Osteo) {
        use crate::model::template::Level;
        clear_templates(app);
        let _ = app.update(Message::Navigate(Page::Templates));
        tpl(app, TemplatesMessage::New);
        tpl(app, TemplatesMessage::NameChanged("Dorsalgie".into()));
        tpl(app, TemplatesMessage::KeywordInput("do".into()));
        tpl(app, TemplatesMessage::AddKeyword);
        assert!(
            app.templates_form.as_ref().unwrap().error.is_some(),
            "trop court"
        );
        tpl(app, TemplatesMessage::KeywordInput("dorsalgie".into()));
        tpl(app, TemplatesMessage::AddKeyword);
        for ch in "Point dorsal : …".chars() {
            tpl(
                app,
                TemplatesMessage::Edit(TextField::Anamnesis, Action::Edit(Edit::Insert(ch))),
            );
        }
        tpl(app, TemplatesMessage::AddFlag);
        tpl(
            app,
            TemplatesMessage::FlagLabel(0, "Douleur thoracique".into()),
        );
        tpl(app, TemplatesMessage::FlagLevel(0, Level::Urgent));
        tpl(app, TemplatesMessage::ActiveToggled(true));
        tpl(app, TemplatesMessage::Save);
    }

    #[test]
    fn age_de_proposition_dans_l_editeur() {
        let mut app = app();
        create_dorsalgie(&mut app);
        let form = |app: &Osteo| app.templates_form.as_ref().unwrap().to_template();
        tpl(&mut app, TemplatesMessage::AgeInput("2a4".into()));
        assert_eq!(
            form(&app).body.max_age_months,
            Some(24),
            "chiffres seulement"
        );
        tpl(&mut app, TemplatesMessage::AgeInput("300".into()));
        tpl(&mut app, TemplatesMessage::Save);
        let error = app.templates_form.as_ref().unwrap().error.clone();
        assert_eq!(
            error.as_deref(),
            Some("Indiquez un nombre de mois entre 1 et 216, ou laissez vide.")
        );
        assert_eq!(
            app.templates[0].body.max_age_months, None,
            "rien d'enregistré"
        );
        // Annuler restaure la valeur enregistrée.
        tpl(&mut app, TemplatesMessage::Revert);
        assert_eq!(form(&app).body.max_age_months, None);
        tpl(&mut app, TemplatesMessage::AgeInput("24".into()));
        tpl(&mut app, TemplatesMessage::Save);
        assert_eq!(app.templates[0].body.max_age_months, Some(24));
        // Vide : jamais.
        tpl(&mut app, TemplatesMessage::AgeInput(String::new()));
        tpl(&mut app, TemplatesMessage::Save);
        assert_eq!(app.templates[0].body.max_age_months, None);
    }

    #[test]
    fn creer_un_modele_puis_le_voir_propose() {
        let mut app = app();
        create_dorsalgie(&mut app);
        assert_eq!(app.notice(), Some("Modèle enregistré."));
        let form = app.templates_form.as_ref().unwrap();
        assert!(!form.dirty);
        assert!(form.id().is_some());
        let saved = &app.templates[0];
        assert_eq!(saved.name, "Dorsalgie");
        assert_eq!(saved.body.keywords, ["dorsalgie"]);
        assert_eq!(saved.body.text(TextField::Anamnesis), "Point dorsal : …");
        assert_eq!(saved.body.flags.len(), 1);

        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Dorsalgie haute");
        assert_eq!(suggested(&app), ["Dorsalgie"]);

        // En brouillon : plus proposé.
        let _ = app.update(Message::Navigate(Page::Templates));
        tpl(&mut app, TemplatesMessage::ActiveToggled(false));
        tpl(&mut app, TemplatesMessage::Save);
        let _ = app.update(Message::Navigate(Page::Patients));
        assert!(suggested(&app).is_empty());
    }

    #[test]
    fn nom_en_double_refuse_dans_le_formulaire() {
        let mut app = app();
        create_dorsalgie(&mut app);
        tpl(&mut app, TemplatesMessage::New);
        tpl(&mut app, TemplatesMessage::NameChanged("DORSALGIE".into()));
        tpl(&mut app, TemplatesMessage::Save);
        let form = app.templates_form.as_ref().unwrap();
        assert_eq!(
            form.error.as_deref(),
            Some("Vous avez déjà un modèle de ce nom.")
        );
        assert!(form.id().is_none());
        assert_eq!(app.templates.len(), 1, "rien en base");

        // Un drapeau sans libellé est refusé aussi.
        tpl(
            &mut app,
            TemplatesMessage::NameChanged("Cervicalgie".into()),
        );
        tpl(&mut app, TemplatesMessage::AddFlag);
        tpl(&mut app, TemplatesMessage::Save);
        assert!(
            app.templates_form
                .as_ref()
                .unwrap()
                .error
                .as_deref()
                .unwrap()
                .contains("n° 1")
        );
        assert_eq!(app.templates.len(), 1);
    }

    #[test]
    fn modifications_non_enregistrees_protegees() {
        let mut app = app();
        create_dorsalgie(&mut app);
        let id = app.templates[0].id.unwrap();
        tpl(
            &mut app,
            TemplatesMessage::NameChanged("Dorsalgie basse".into()),
        );
        // Changer de modèle est refusé tant que rien n'est enregistré.
        tpl(&mut app, TemplatesMessage::New);
        let form = app.templates_form.as_ref().unwrap();
        assert_eq!(form.id(), Some(id));
        assert!(form.error.is_some());
        // Changer de page garde le brouillon.
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::Navigate(Page::Templates));
        assert_eq!(
            app.templates_form.as_ref().unwrap().draft().name,
            "Dorsalgie basse"
        );
        // Annuler les modifications.
        tpl(&mut app, TemplatesMessage::Revert);
        let form = app.templates_form.as_ref().unwrap();
        assert_eq!(form.draft().name, "Dorsalgie");
        assert!(!form.dirty);
    }

    #[test]
    fn dupliquer_et_supprimer_un_modele() {
        let mut app = app();
        create_dorsalgie(&mut app);
        let id = app.templates[0].id.unwrap();

        // Une consultation qui a utilisé le modèle.
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Dorsalgie");
        let _ = app.update(Message::Editor(EditorMessage::ApplyTemplate(id)));
        let _ = app.update(Message::Autosave);
        let before = stored(&app);

        let _ = app.update(Message::Navigate(Page::Templates));
        tpl(&mut app, TemplatesMessage::Duplicate);
        assert_eq!(app.templates.len(), 2);
        let copy = app.templates_form.as_ref().unwrap();
        assert_eq!(copy.draft().name, "Dorsalgie (copie)");
        assert!(!copy.draft().active);

        tpl(&mut app, TemplatesMessage::Select(id));
        tpl(&mut app, TemplatesMessage::AskDelete);
        tpl(&mut app, TemplatesMessage::Delete);
        assert_eq!(app.notice(), Some("Modèle supprimé."));
        let names: Vec<&str> = app.templates.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Dorsalgie (copie)"]);
        assert_eq!(stored(&app), before, "la consultation ne change pas");
    }

    #[test]
    fn exemples_fournis_en_brouillon_a_la_premiere_connexion() {
        let mut app = app();
        let _ = app.update(Message::Navigate(Page::Templates));
        let names: Vec<&str> = app.templates.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names.len(),
            crate::model::template_examples::examples().len()
        );
        assert!(names.contains(&"Lombalgie") && names.contains(&"Nourrisson"));
        assert!(app.templates.iter().all(|t| t.is_example && !t.active));
        // Le premier de la liste (par nom) est ouvert.
        assert_eq!(
            app.templates_form.as_ref().unwrap().draft().name,
            "ATM / mâchoire"
        );

        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::NewConsultation);
        set_reason(&mut app, "Lumbago");
        assert!(suggested(&app).is_empty(), "pas proposé avant activation");

        // Activation de « Lombalgie » : la mention disparaît, il est proposé.
        let lombalgie = app
            .templates
            .iter()
            .find(|t| t.name == "Lombalgie")
            .and_then(|t| t.id)
            .unwrap();
        let _ = app.update(Message::Navigate(Page::Templates));
        tpl(&mut app, TemplatesMessage::Select(lombalgie));
        tpl(&mut app, TemplatesMessage::ActiveToggled(true));
        tpl(&mut app, TemplatesMessage::Save);
        let saved = app
            .templates
            .iter()
            .find(|t| t.id == Some(lombalgie))
            .unwrap();
        assert!(saved.active && !saved.is_example);
        let _ = app.update(Message::Navigate(Page::Patients));
        assert_eq!(suggested(&app), ["Lombalgie"]);

        // Supprimés puis reconnexion : pas recréés.
        clear_templates(&mut app);
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert!(app.templates.is_empty());
    }

    // ─────────────── Premier démarrage, connexion, cabinets ───────────────

    #[test]
    fn modeles_du_praticien_connecte_charges() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        app.db
            .conn_for_tests()
            .execute(
                "INSERT INTO practitioners (id, family_name, profile, created_at)
                 VALUES (99, 'Durand', '{}', '')",
                [],
            )
            .unwrap();
        app.db
            .insert_template(&Template::new(me, "Mon dos"))
            .unwrap();
        app.db
            .insert_template(&Template::new(99, "Hallux valgus"))
            .unwrap();

        // Rechargés à la connexion suivante.
        let _ = app.update(Message::Lock);
        assert!(app.templates.is_empty(), "vidés au verrouillage");
        login(&mut app, me, PASSWORD);
        let names: Vec<&str> = app.templates.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names.len(),
            crate::model::template_examples::examples().len() + 1,
            "les siens et ses exemples, pas ceux d'un autre praticien"
        );
        assert!(names.contains(&"Mon dos") && names.contains(&"Lombalgie"));
        assert!(!names.contains(&"Hallux valgus"));
    }

    #[test]
    fn premier_demarrage_cree_praticien_et_cabinet() {
        let app = app();
        let p = app.practitioner().unwrap();
        assert_eq!(p.full_name(), "Camille DUPONT");
        assert!(p.has_password);
        let cabinet = app.session.as_ref().unwrap().cabinet.clone().unwrap();
        assert_eq!(cabinet.display_name(), "Cabinet Bellecour");
        assert_eq!(p.profile.default_cabinet, cabinet.id);
        assert_eq!(
            app.siret_for(p.id.unwrap(), cabinet.id.unwrap()).as_deref(),
            Some("12345678900012")
        );
    }

    #[test]
    fn verrouiller_puis_se_reconnecter() {
        let mut app = app();
        let id = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        assert!(matches!(app.screen, Screen::Login(_)));
        assert!(app.session.is_none());

        login(&mut app, id, "mauvais mot de passe");
        assert!(
            matches!(&app.screen, Screen::Login(f) if f.error.as_deref() == Some("Mot de passe incorrect."))
        );

        login(&mut app, id, PASSWORD);
        assert!(matches!(app.screen, Screen::Main));
        assert_eq!(app.practitioner_id(), Some(id));
    }

    #[test]
    fn au_redemarrage_on_arrive_sur_la_connexion() {
        let mut app = app();
        let id = app.practitioner_id().unwrap();
        let db = std::mem::replace(&mut app.db, Db::open_in_memory().unwrap());
        let reopened = Osteo::with_db(db, test_dirs());
        // Le dernier praticien et son cabinet par défaut sont présélectionnés.
        match &reopened.screen {
            Screen::Login(form) => {
                assert_eq!(form.selected, Some(id));
                assert!(form.cabinet.is_some());
            }
            _ => panic!("écran de connexion attendu"),
        }
    }

    #[test]
    fn un_praticien_repris_choisit_son_mot_de_passe() {
        let mut app = app();
        let id = app.practitioner_id().unwrap();
        // Simule un praticien repris d'une ancienne version (sans mot de passe).
        app.db
            .conn_for_tests()
            .execute("UPDATE practitioners SET password_hash = NULL", [])
            .unwrap();
        let _ = app.update(Message::Lock);

        let _ = app.update(Message::Auth(AuthMessage::LoginSelect(id)));
        let _ = app.update(Message::Auth(AuthMessage::LoginPassword(
            "nouveau mdp".into(),
        )));
        let _ = app.update(Message::Auth(AuthMessage::LoginConfirm("autre".into())));
        let _ = app.update(Message::Auth(AuthMessage::LoginSubmit));
        assert!(
            matches!(app.screen, Screen::Login(_)),
            "confirmation différente : refusé"
        );

        let _ = app.update(Message::Auth(AuthMessage::LoginConfirm(
            "nouveau mdp".into(),
        )));
        let _ = app.update(Message::Auth(AuthMessage::LoginSubmit));
        assert!(matches!(app.screen, Screen::Main));
        assert!(app.db.check_password(id, "nouveau mdp").unwrap());
    }

    #[test]
    fn ajouter_un_cabinet_et_y_travailler() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::Navigate(Page::Settings));
        let _ = app.update(Message::Settings(SettingsMessage::NewCabinet));
        for (field, value) in [
            (CabinetField::Name, "Be Good Fitness"),
            (CabinetField::Street, "5 rue du Sport"),
            (CabinetField::City, "Villeurbanne"),
            (CabinetField::Siret, "12345678900020"),
        ] {
            let _ = app.update(Message::Settings(SettingsMessage::CabinetChanged(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Settings(SettingsMessage::SaveCabinet));
        assert_eq!(app.cabinets.len(), 2, "{:?}", app.error());
        let second = app.cabinets[1].id.unwrap();

        // On change de cabinet : la consultation et la facture suivent.
        let _ = app.update(Message::SwitchCabinet(second));
        let _ = app.update(Message::Navigate(Page::Patients));
        bill_new_consultation(&mut app);
        assert_eq!(stored(&app)[0].cabinet_id, Some(second));
        let invoice = &app.invoices[0];
        assert_eq!(invoice.cabinet_id, Some(second));
        assert_eq!(
            invoice.snapshot.issuer.siret, "12345678900020",
            "le SIRET de ce cabinet"
        );
        assert_eq!(invoice.snapshot.issuer.address_city, "Villeurbanne");
    }

    // ─────────────── Tableau de bord ───────────────

    #[test]
    fn tableau_de_bord_a_la_connexion() {
        let mut app = app();
        let id = app.practitioner_id().unwrap();
        configure(&mut app);
        // Une séance facturée (réglée sur-le-champ), une autre seulement commencée.
        bill_new_consultation(&mut app);
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Cervicalgie".into(),
        )));

        // On se reconnecte : on arrive sur le tableau de bord, à jour.
        let _ = app.update(Message::Lock);
        login(&mut app, id, PASSWORD);
        assert_eq!(app.page, Page::Dashboard);
        let s = &app.dashboard.stats;
        assert_eq!(s.consultations, 2, "les deux séances de ce mois-ci");
        assert_eq!(s.patients_seen, 1);
        assert_eq!(s.reasons.len(), 2);
        assert_eq!(
            s.todo.in_progress, 1,
            "la facturation a clôturé la première"
        );
        assert_eq!(s.todo.unbilled, 0);
        assert_eq!(s.todo.unpaid, 0);
        assert!(s.revenue.cents() > 0);
        assert_eq!(s.cashed, s.revenue);

        // Changer de période recalcule ; l'année dernière est vide.
        let _ = app.update(Message::Dashboard(DashboardMessage::Period(
            stats::Period::Year,
        )));
        let _ = app.update(Message::Dashboard(DashboardMessage::Previous));
        assert_eq!(app.dashboard.stats.consultations, 0);
        // « Cette année » ramène à l'année en cours.
        let _ = app.update(Message::Dashboard(DashboardMessage::Today));
        assert_eq!(app.dashboard.stats.consultations, 2);

        // « Factures à encaisser » mène aux factures impayées.
        let _ = app.update(Message::Dashboard(DashboardMessage::ShowUnpaid));
        assert_eq!(app.page, Page::Invoices);
        assert_eq!(app.invoice_selection.filter, Filter::Unpaid);
    }

    #[test]
    fn deux_praticiens_ont_chacun_leurs_factures() {
        let mut app = app();
        configure(&mut app);
        bill_new_consultation(&mut app);
        assert_eq!(
            app.invoices[0].number(),
            format!("{}-0001", app.invoices[0].year)
        );

        // Ajout d'une collègue, qui se connecte et complète son profil.
        let _ = app.update(Message::Navigate(Page::Settings));
        for (field, value) in [
            (NewPractitionerField::FirstName, "Inès"),
            (NewPractitionerField::FamilyName, "Moreau"),
            (NewPractitionerField::Password, "collegue123"),
            (NewPractitionerField::Confirm, "collegue123"),
        ] {
            let _ = app.update(Message::Settings(SettingsMessage::NewPractitionerChanged(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Settings(SettingsMessage::AddPractitioner));
        let colleague = app
            .practitioners
            .iter()
            .find(|p| p.family_name == "Moreau")
            .and_then(|p| p.id)
            .unwrap();

        let _ = app.update(Message::Lock);
        login(&mut app, colleague, "collegue123");
        assert!(matches!(app.screen, Screen::Main));
        assert!(
            app.invoices.is_empty(),
            "elle ne voit pas les factures de sa collègue"
        );
        // Elle exerce dans le même cabinet, avec son propre SIRET.
        let cabinet = app.session.as_ref().unwrap().cabinet.clone().unwrap();
        let _ = app.update(Message::Navigate(Page::Settings));
        let _ = app.update(Message::Settings(SettingsMessage::EditCabinet(
            cabinet.id.unwrap(),
        )));
        let _ = app.update(Message::Settings(SettingsMessage::CabinetChanged(
            CabinetField::Siret,
            "98765432100011".into(),
        )));
        let _ = app.update(Message::Settings(SettingsMessage::SaveCabinet));
        configure(&mut app);

        // Les patients sont partagés : elle voit l'historique, et facture à son tour.
        assert!(!app.patients.is_empty());
        bill_new_consultation(&mut app);
        let invoice = &app.invoices[0];
        assert_eq!(invoice.sequence, 1, "sa propre numérotation");
        assert_eq!(invoice.snapshot.issuer.practitioner_family_name, "MOREAU");
        assert_eq!(invoice.snapshot.issuer.siret, "98765432100011");
    }

    #[test]
    fn changer_son_mot_de_passe_exige_l_ancien() {
        let mut app = app();
        let id = app.practitioner_id().unwrap();
        let _ = app.update(Message::Navigate(Page::Profile));
        let field = |f, v: &str| Message::Profile(ProfileMessage::Changed(f, v.into()));
        let _ = app.update(field(ProfileField::CurrentPassword, "faux"));
        let _ = app.update(field(ProfileField::NewPassword, "tout nouveau"));
        let _ = app.update(field(ProfileField::ConfirmPassword, "tout nouveau"));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Password)));
        assert!(
            app.db.check_password(id, PASSWORD).unwrap(),
            "ancien mot de passe faux : rien ne change"
        );

        let _ = app.update(field(ProfileField::CurrentPassword, PASSWORD));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Password)));
        assert!(app.db.check_password(id, "tout nouveau").unwrap());
    }

    #[test]
    fn theme_retire_au_profil_donne_clair() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        // Un profil enregistré avant le retrait des thèmes néobrutalistes.
        let mut p = app.db.practitioner(me).unwrap();
        p.profile.theme = "neobrutal-rounded".into();
        app.db.update_practitioner(&p).unwrap();

        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert_eq!(app.theme.theme, ThemeName::Clair);
        assert_eq!(app.error(), None);
        // Aucune réécriture : l'ancien code attend le prochain choix.
        assert_eq!(
            app.db.practitioner(me).unwrap().profile.theme,
            "neobrutal-rounded"
        );
    }

    #[test]
    fn theme_choisi_dans_le_profil() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        // Une collègue, qui garde le thème par défaut.
        let _ = app.update(Message::Navigate(Page::Settings));
        for (field, value) in [
            (NewPractitionerField::FirstName, "Inès"),
            (NewPractitionerField::FamilyName, "Moreau"),
            (NewPractitionerField::Password, "collegue123"),
            (NewPractitionerField::Confirm, "collegue123"),
        ] {
            let _ = app.update(Message::Settings(SettingsMessage::NewPractitionerChanged(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Settings(SettingsMessage::AddPractitioner));
        let colleague = app
            .practitioners
            .iter()
            .find(|p| p.family_name == "Moreau")
            .and_then(|p| p.id)
            .unwrap();

        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::ThemePicked(
            ThemeName::CatppuccinLatte,
        )));
        assert_eq!(app.theme.theme, ThemeName::CatppuccinLatte);
        assert_eq!(
            app.db.practitioner(me).unwrap().profile.theme,
            "catppuccin-latte"
        );

        let _ = app.update(Message::Lock);
        login(&mut app, colleague, "collegue123");
        assert_eq!(
            app.theme.theme,
            ThemeName::Clair,
            "la collègue garde le sien"
        );
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert_eq!(
            app.theme.theme,
            ThemeName::CatppuccinLatte,
            "toujours actif"
        );
    }

    #[test]
    fn theme_sombre_choisi_dans_le_profil() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::ThemePicked(
            ThemeName::Sombre,
        )));
        assert_eq!(app.theme.theme, ThemeName::Sombre);
        assert_eq!(app.db.practitioner(me).unwrap().profile.theme, "sombre");

        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert_eq!(
            app.theme.theme,
            ThemeName::Sombre,
            "retrouvé à la reconnexion"
        );
    }

    /// Ajoute un praticien depuis les paramètres (l'administrateur est
    /// connecté) ; renvoie son identifiant.
    fn add_practitioner(app: &mut Osteo, first: &str, family: &str, admin: bool) -> i64 {
        let _ = app.update(Message::Navigate(Page::Settings));
        for (field, value) in [
            (NewPractitionerField::FirstName, first),
            (NewPractitionerField::FamilyName, family),
            (NewPractitionerField::Password, "collegue123"),
            (NewPractitionerField::Confirm, "collegue123"),
        ] {
            let _ = app.update(Message::Settings(SettingsMessage::NewPractitionerChanged(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Settings(SettingsMessage::NewPractitionerAdmin(
            admin,
        )));
        let _ = app.update(Message::Settings(SettingsMessage::AddPractitioner));
        app.practitioners
            .iter()
            .find(|p| p.family_name == family)
            .and_then(|p| p.id)
            .expect("praticien ajouté")
    }

    fn pick_accent(app: &mut Osteo, hue: Hue) {
        let _ = app.update(Message::Profile(ProfileMessage::AccentPicked(hue)));
    }

    fn pick_theme(app: &mut Osteo, theme: ThemeName) {
        let _ = app.update(Message::Profile(ProfileMessage::ThemePicked(theme)));
    }

    #[test]
    fn accent_choisi_dans_le_profil() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        // Une collègue, qui garde l'accent d'origine.
        let colleague = add_practitioner(&mut app, "Inès", "Moreau", false);

        let _ = app.update(Message::Navigate(Page::Profile));
        pick_theme(&mut app, ThemeName::CatppuccinLatte);
        pick_accent(&mut app, Hue::Vert);
        let vert = Look::new(ThemeName::CatppuccinLatte, Some(Hue::Vert));
        assert_eq!(app.theme, vert);
        assert_eq!(vert.colors().accent, crate::theme::hex(0x327D22));
        let profile = app.db.practitioner(me).unwrap().profile;
        assert_eq!(
            (profile.theme.as_str(), profile.accent.as_str()),
            ("catppuccin-latte", "vert")
        );

        let _ = app.update(Message::Lock);
        assert_eq!(app.theme, vert, "l'écran de connexion garde son accent");
        login(&mut app, colleague, "collegue123");
        assert_eq!(app.theme, Look::default(), "la collègue garde le sien");
        assert!(std::ptr::eq(app.colors(), ThemeName::Clair.colors()));
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert_eq!(app.theme, vert, "retrouvé à la reconnexion");
        assert!(std::ptr::eq(app.colors(), vert.colors()));
    }

    #[test]
    fn la_teinte_suit_le_praticien_d_un_theme_a_l_autre() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Navigate(Page::Profile));
        pick_theme(&mut app, ThemeName::CatppuccinLatte);
        pick_accent(&mut app, Hue::Vert);

        pick_theme(&mut app, ThemeName::CatppuccinMocha);
        assert_eq!(app.theme.accent().hue, Hue::Vert, "Mocha a aussi du vert");
        // Rosé Pine n'a pas de vert : accent d'origine, sans rien oublier.
        pick_theme(&mut app, ThemeName::RosePineMoon);
        assert_eq!(app.theme.accent().label, "Iris");
        assert_eq!(app.db.practitioner(me).unwrap().profile.accent, "vert");
        pick_theme(&mut app, ThemeName::CatppuccinLatte);
        assert_eq!(app.theme.accent().hue, Hue::Vert, "le vert revient");

        // Après relance, même chose.
        pick_theme(&mut app, ThemeName::RosePineMoon);
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert_eq!(app.theme.accent().label, "Iris");
        pick_theme(&mut app, ThemeName::CatppuccinMocha);
        assert_eq!(app.theme.accent().hue, Hue::Vert);
    }

    #[test]
    fn un_accent_inconnu_donne_l_origine_sans_erreur() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        let mut p = app.db.practitioner(me).unwrap();
        p.profile.theme = "catppuccin-latte".into();
        p.profile.accent = "turquoise-future".into();
        app.db.update_practitioner(&p).unwrap();
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert!(std::ptr::eq(
            app.colors(),
            ThemeName::CatppuccinLatte.colors()
        ));
        assert_eq!(app.error(), None);
    }

    #[test]
    fn le_theme_et_le_cabinet_par_defaut_suivent_le_praticien() {
        let mut app = app();
        let id = app.practitioner_id().unwrap();
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::ThemePicked(
            ThemeName::Nord,
        )));
        assert_eq!(app.theme.theme, ThemeName::Nord);
        // Enregistrer une carte ensuite ne remet pas l'ancien thème.
        let _ = app.update(Message::Profile(ProfileMessage::Changed(
            ProfileField::Title,
            "D.O.".into(),
        )));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Identity)));
        assert_eq!(app.db.practitioner(id).unwrap().profile.theme, "nord");

        let cabinet = app.cabinets[0].clone();
        let choice = CabinetChoice {
            id: cabinet.id.unwrap(),
            name: cabinet.display_name(),
        };
        let _ = app.update(Message::Profile(ProfileMessage::DefaultCabinetPicked(
            choice,
        )));
        assert_eq!(
            app.db.practitioner(id).unwrap().profile.default_cabinet,
            cabinet.id
        );
    }

    // ───────────────────── Consultations ─────────────────────

    #[test]
    fn la_saisie_est_enregistree_par_l_autosave() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "Douleur lombaire");
        assert!(app.editor.as_ref().unwrap().dirty);
        let _ = app.update(Message::Autosave);
        assert!(!app.editor.as_ref().unwrap().dirty);
        let saved = &stored(&app)[0];
        assert_eq!(saved.text(TextField::Anamnesis), "Douleur lombaire");
        assert_eq!(
            saved.practitioner_id,
            app.practitioner_id(),
            "le praticien est noté"
        );
    }

    #[test]
    fn changer_de_patient_enregistre_la_saisie() {
        let mut app = app();
        let first = app.selected.unwrap();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Cervicalgie".into(),
        )));
        let other = app
            .patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&id| id != first)
            .unwrap();
        let _ = app.update(Message::PatientSelected(other));
        assert_eq!(
            app.db.consultations_of(first).unwrap()[0].reason,
            "Cervicalgie"
        );
    }

    #[test]
    fn supprimer_une_consultation_en_cours() {
        let mut app = app();
        let before = stored(&app).len();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Lombalgie".into(),
        )));
        assert!(app.consultation_deletable());
        // Demander puis renoncer ne supprime rien.
        let _ = app.update(Message::Editor(EditorMessage::AskDelete));
        let _ = app.update(Message::Editor(EditorMessage::AbortDelete));
        assert!(app.editor.is_some());
        let _ = app.update(Message::Editor(EditorMessage::AskDelete));
        let _ = app.update(Message::Editor(EditorMessage::Delete));
        assert!(app.editor.is_none(), "l'éditeur se ferme");
        assert_eq!(stored(&app).len(), before, "la consultation a disparu");
        assert_eq!(app.consultations.len(), before);
    }

    #[test]
    fn une_consultation_cloturee_ou_facturee_ne_se_supprime_pas() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Cervicalgie".into(),
        )));
        close_not_billed(&mut app, "Séance offerte");
        assert!(!app.consultation_deletable(), "clôturée");
        let _ = app.update(Message::Editor(EditorMessage::Delete));
        assert!(app.editor.is_some());
        let _ = app.update(Message::Editor(EditorMessage::StartEdit));
        assert!(!app.consultation_deletable(), "en édition");

        // Facturée puis éditée : la facture garde sa consultation.
        bill_new_consultation(&mut app);
        let _ = app.update(Message::Editor(EditorMessage::StartEdit));
        let count = stored(&app).len();
        assert!(!app.consultation_deletable(), "facturée");
        let _ = app.update(Message::Editor(EditorMessage::Delete));
        assert_eq!(stored(&app).len(), count);
    }

    /// Un autre patient de la liste que celui qui est sélectionné.
    fn other_patient(app: &Osteo) -> i64 {
        app.patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&id| Some(id) != app.selected)
            .unwrap()
    }

    #[test]
    fn un_formulaire_vierge_se_quitte_en_cliquant_un_patient() {
        let mut app = app();
        let other = other_patient(&app);
        let _ = app.update(Message::NewPatient);
        let _ = app.update(Message::PatientSelected(other));
        assert!(app.form.is_none(), "rien de saisi : pas de question");
        assert_eq!(app.selected, Some(other));
    }

    #[test]
    fn abandonner_la_saisie_demande_confirmation() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        let count = app.patients.len();
        let other = other_patient(&app);
        let _ = app.update(Message::NewPatient);
        let _ = app.update(Message::Form(FormMessage::Changed(
            Field::FamilyName,
            "Nouveau".into(),
        )));

        // Premier clic : on demande, sans rien perdre.
        let _ = app.update(Message::PatientSelected(other));
        let form = app.form.as_ref().expect("le formulaire reste ouvert");
        assert_eq!(form.leaving_for, Some(other));
        let _ = app.update(Message::Form(FormMessage::KeepEditing));
        assert_eq!(app.form.as_ref().unwrap().leaving_for, None);
        assert_ne!(app.selected, Some(other));

        // Second essai, cette fois on abandonne.
        let _ = app.update(Message::PatientSelected(other));
        let _ = app.update(Message::Form(FormMessage::Abandon));
        assert!(app.form.is_none());
        assert_eq!(app.selected, Some(other));
        assert_eq!(app.patients.len(), count, "rien n'a été enregistré");
    }

    #[test]
    fn abandonner_une_modification_du_patient_affiche() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        let id = app.selected.unwrap();
        let name = app.selected_patient().unwrap().family_name.clone();
        let _ = app.update(Message::EditPatient);
        let _ = app.update(Message::Form(FormMessage::Changed(
            Field::FamilyName,
            "Autre".into(),
        )));
        let _ = app.update(Message::PatientSelected(id));
        assert!(app.form.is_some(), "confirmation demandée");
        let _ = app.update(Message::Form(FormMessage::Abandon));
        assert!(app.form.is_none());
        assert_eq!(app.selected, Some(id));
        assert_eq!(app.selected_patient().unwrap().family_name, name);
    }

    #[test]
    fn une_consultation_laissee_vide_est_supprimee() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        assert_eq!(stored(&app).len(), 1);
        let _ = app.update(Message::NewConsultation); // ferme la première, vide
        assert_eq!(stored(&app).len(), 1, "la consultation vide a disparu");
    }

    #[test]
    fn la_fermeture_de_la_fenetre_enregistre() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Treatment, "HVLA");
        let _ = app.update(Message::CloseRequested);
        assert_eq!(stored(&app)[0].text(TextField::Treatment), "HVLA");
    }

    #[test]
    fn verrouiller_enregistre_la_saisie() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Treatment, "Tissulaire");
        let _ = app.update(Message::Lock);
        let patient = app.patients[0].id.unwrap();
        assert_eq!(
            app.db.consultations_of(patient).unwrap()[0].text(TextField::Treatment),
            "Tissulaire"
        );
    }

    #[test]
    fn une_consultation_cloturee_est_verrouillee() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Conclusion, "OK");
        close_not_billed(&mut app, "Séance offerte");
        assert!(stored(&app)[0].is_closed());
        type_text(&mut app, TextField::Conclusion, " modifié");
        let _ = app.update(Message::Autosave);
        assert_eq!(stored(&app)[0].text(TextField::Conclusion), "OK");
    }

    #[test]
    fn deuxieme_consultation_est_un_suivi() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Lombalgie".into(),
        )));
        let _ = app.update(Message::NewConsultation);
        assert_eq!(stored(&app)[0].kind, Kind::Continuation);
    }

    // ───────────────────── Facturation ─────────────────────

    #[test]
    fn facturer_sans_profil_complet_est_impossible() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::Close));
        assert!(matches!(
            app.billing(),
            Some(Billing::Form { missing, .. }) if !missing.is_empty()
        ));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        assert!(app.invoices.is_empty());
        assert!(!stored(&app)[0].is_closed());
    }

    #[test]
    fn facturer_une_consultation() {
        let mut app = app();
        configure(&mut app);
        bill_new_consultation(&mut app);

        assert_eq!(app.invoices.len(), 1, "{:?}", app.error());
        let invoice = &app.invoices[0];
        assert_eq!(
            invoice.amount,
            app.practitioner().unwrap().profile.default_rate().amount
        );
        assert!(invoice.paid_on.is_some(), "réglée par défaut");
        assert_eq!(invoice.snapshot.rate.as_deref(), Some("Consultation"));
        assert!(
            stored(&app)[0].is_closed(),
            "la consultation facturée est clôturée"
        );
        assert!(matches!(app.billing(), Some(Billing::Invoiced(_))));
        let pdf = app.dirs.invoices.join(invoice.year.to_string());
        assert!(
            std::fs::read_dir(pdf).unwrap().count() >= 1,
            "le PDF est écrit"
        );
    }

    #[test]
    fn montant_invalide_refuse() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::AmountChanged(
            "abc".into(),
        )));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        assert!(app.invoices.is_empty());
        assert!(app.closing.as_ref().unwrap().error.is_some());
        assert!(
            !stored(&app)[0].is_closed(),
            "une erreur laisse la consultation en cours"
        );
    }

    #[test]
    fn annuler_puis_refacturer() {
        let mut app = app();
        configure(&mut app);
        bill_new_consultation(&mut app);
        let first = app.invoices[0].id.unwrap();
        let _ = app.update(Message::AskCancelInvoice(first));
        let _ = app.update(Message::ConfirmCancelInvoice(first));
        assert_eq!(app.invoices.len(), 2, "un avoir a été émis");
        assert!(
            matches!(app.billing(), Some(Billing::Undecided)),
            "on peut refacturer"
        );
        let _ = app.update(Message::Billing(BillingMessage::Decide));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        let numbers: Vec<i64> = app.invoices.iter().map(|i| i.sequence).collect();
        assert_eq!(
            numbers,
            vec![3, 2, 1],
            "numérotation continue, avoir compris"
        );
    }

    #[test]
    fn encaisser_une_facture_impayee() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::PaidToggled(false)));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        let id = app.invoices[0].id.unwrap();
        assert!(app.invoices[0].paid_on.is_none());
        // « Marquer payée » demande d'abord comment le patient a payé.
        let _ = app.update(Message::AskInvoicePayment(id));
        assert_eq!(app.confirm_paid, Some(id));
        assert!(
            app.invoices[0].paid_on.is_none(),
            "rien n'est encore encaissé"
        );
        let _ = app.update(Message::AbortInvoicePayment);
        assert_eq!(app.confirm_paid, None);
        assert!(app.invoices[0].paid_on.is_none());

        let _ = app.update(Message::AskInvoicePayment(id));
        let _ = app.update(Message::MarkInvoicePaid(id, PaymentMethod::Check));
        assert!(app.invoices[0].paid_on.is_some());
        assert_eq!(app.invoices[0].payment_method, PaymentMethod::Check);
        assert_eq!(app.confirm_paid, None);
    }

    #[test]
    fn facturer_avec_un_tarif_partenaire() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::AddRate));
        for (field, value) in [
            (RateField::Name, "Be Good Fitness"),
            (
                RateField::Label,
                "Consultation d'ostéopathie (partenariat Be Good Fitness)",
            ),
            (RateField::Amount, "50"),
        ] {
            let _ = app.update(Message::Profile(ProfileMessage::RateChanged(
                1,
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Rates)));
        assert_eq!(
            app.practitioner().unwrap().profile.rates.len(),
            2,
            "{:?}",
            app.profile_form.as_ref().unwrap().error()
        );

        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::RatePicked(1)));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        let invoice = &app.invoices[0];
        assert_eq!(invoice.amount, Amount(5000));
        assert_eq!(invoice.snapshot.rate.as_deref(), Some("Be Good Fitness"));
    }

    // ─────────────── Suppression d'un patient (RGPD) ───────────────

    /// Ouvre la fenêtre de suppression du patient affiché et recopie `typed`.
    fn ask_delete(app: &mut Osteo, typed: &str) {
        let _ = app.update(Message::DeletePatient(DeleteMessage::Open));
        let _ = app.update(Message::DeletePatient(DeleteMessage::Typed(typed.into())));
    }

    fn selected_family_name(app: &Osteo) -> String {
        app.selected_patient().unwrap().family_name.clone()
    }

    #[test]
    fn suppression_demande_le_nom() {
        let mut app = app();
        let id = app.selected.unwrap();
        let name = selected_family_name(&app);
        let count = app.patients.len();

        ask_delete(&mut app, "pas le bon nom");
        assert!(app.delete_form.is_some(), "la fenêtre s'ouvre");
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        assert_eq!(app.patients.len(), count, "mauvais nom : rien n'est effacé");

        let _ = app.update(Message::DeletePatient(DeleteMessage::Close));
        assert!(app.delete_form.is_none());
        ask_delete(&mut app, &name);
        let _ = app.update(Message::Escape);
        assert!(app.delete_form.is_none(), "Échap ferme");
        assert_eq!(app.patients.len(), count);

        ask_delete(&mut app, &crate::model::text::fold(&name).to_uppercase());
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        assert!(app.delete_form.is_none());
        assert_eq!(app.patients.len(), count - 1);
        assert!(app.patients.iter().all(|p| p.id != Some(id)));
        assert!(app.db.patients().unwrap().iter().all(|p| p.id != Some(id)));
        assert_ne!(app.selected, Some(id), "un autre patient est affiché");
        assert!(app.notice().is_some());
    }

    #[test]
    fn suppression_garde_les_factures() {
        let mut app = app();
        configure(&mut app);
        bill_new_consultation(&mut app);
        bill_new_consultation(&mut app);
        // Une troisième, non réglée.
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::PaidToggled(false)));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        let first = app.invoices.iter().map(|i| i.id.unwrap()).min().unwrap();
        let _ = app.update(Message::ConfirmCancelInvoice(first));
        assert_eq!(app.invoices.len(), 4, "3 factures et 1 avoir");

        let render = |app: &Osteo, i: &Invoice| {
            pdf::render(i, None, &app.visuals(&i.snapshot.issuer)).unwrap()
        };
        let before: Vec<(String, Amount, String, Vec<u8>)> = app
            .invoices
            .iter()
            .map(|i| (i.number(), i.amount, i.patient_name(), render(&app, i)))
            .collect();
        app.refresh_dashboard();
        let revenue = app.dashboard.stats.revenue;
        let consultations = app.dashboard.stats.consultations;
        let name = selected_family_name(&app);

        ask_delete(&mut app, &name);
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        assert!(
            app.delete_form.is_none(),
            "{:?}",
            app.delete_form.as_ref().map(|f| &f.error)
        );

        let after: Vec<(String, Amount, String, Vec<u8>)> = app
            .invoices
            .iter()
            .map(|i| (i.number(), i.amount, i.patient_name(), render(&app, i)))
            .collect();
        assert_eq!(after, before, "factures, noms figés et PDF identiques");
        assert_eq!(
            app.dashboard.stats.revenue, revenue,
            "chiffre d'affaires inchangé"
        );
        assert!(
            app.dashboard.stats.consultations < consultations,
            "ses séances sortent des statistiques"
        );
        let csv = invoicing::csv::to_csv(
            &app.invoices.iter().collect::<Vec<_>>(),
            &app.invoices,
            false,
        );
        assert!(
            csv.contains(&crate::model::name::family(&name)),
            "l'export garde le nom figé"
        );

        // Encaisser et annuler restent possibles.
        let unpaid = app
            .invoices
            .iter()
            .find(|i| invoicing::is_unpaid(i))
            .and_then(|i| i.id)
            .unwrap();
        let _ = app.update(Message::AskInvoicePayment(unpaid));
        let _ = app.update(Message::MarkInvoicePaid(unpaid, PaymentMethod::Cash));
        assert!(app.invoice(unpaid).unwrap().paid_on.is_some());
        let _ = app.update(Message::ConfirmCancelInvoice(unpaid));
        assert_eq!(app.invoices.len(), 5, "un avoir de plus");
    }

    #[test]
    fn suppression_fait_une_copie_de_securite() {
        let mut app = app();
        let name = selected_family_name(&app);
        let count = app.patients.len();
        ask_delete(&mut app, &name);
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        let copies = std::fs::read_dir(&app.dirs.backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("avant-suppression-")
            })
            .count();
        assert_eq!(copies, 1);

        // Dossier des sauvegardes impossible à créer : rien n'est supprimé.
        std::fs::remove_dir_all(&app.dirs.backups).unwrap();
        std::fs::write(&app.dirs.backups, "un fichier, pas un dossier").unwrap();
        // Après la suppression, retour à la recherche : on ouvre un autre patient.
        let next = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(next));
        let name = selected_family_name(&app);
        ask_delete(&mut app, &name);
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        let error = app
            .delete_form
            .as_ref()
            .and_then(|f| f.error.clone())
            .unwrap();
        assert!(error.starts_with("Suppression annulée"), "{error}");
        assert_eq!(
            app.patients.len(),
            count - 1,
            "le second patient est toujours là"
        );
        std::fs::remove_file(&app.dirs.backups).unwrap();
    }

    #[test]
    fn suppression_abandonne_la_consultation_ouverte() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "non enregistré");
        let _ = app.update(Message::EditHistory);
        assert!(app.history_form.is_some());
        let name = selected_family_name(&app);
        ask_delete(&mut app, &name);
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        assert!(app.error().is_none(), "{:?}", app.error());
        assert!(app.history_form.is_none());
        assert!(app.closing.is_none());
        assert!(app.document_form.is_none());
    }

    // ─────────────── Clôture : facturée ou non, mode édition ───────────────

    /// Nombre de séances signalées « clôturées sans facture ».
    fn unbilled(app: &mut Osteo) -> usize {
        app.refresh_dashboard();
        app.dashboard.stats.todo.unbilled
    }

    #[test]
    fn cloture_ouvre_le_panneau_sans_cloturer() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        assert!(app.billing().is_none(), "pas de carte avant la clôture");
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let form = app.closing.as_ref().expect("le formulaire s'ouvre");
        assert_eq!(form.mode, ClosingMode::Closing);
        assert_eq!(form.choice, Choice::Billed);
        assert!(!stored(&app)[0].is_closed(), "rien n'est encore clôturé");
        let _ = app.update(Message::Billing(BillingMessage::Abort));
        assert!(app.closing.is_none());
        assert!(app.invoices.is_empty());
        assert!(!stored(&app)[0].is_closed());
    }

    #[test]
    fn cloture_en_facturee() {
        let mut app = app();
        configure(&mut app);
        bill_new_consultation(&mut app);
        assert!(app.closing.is_none());
        assert_eq!(app.invoices.len(), 1);
        let c = &stored(&app)[0];
        assert!(c.is_closed());
        assert!(c.not_billed_reason.is_empty());
    }

    #[test]
    fn cloture_quitter_abandonne_le_panneau() {
        let mut app = app();
        configure(&mut app);
        let first = app.selected.unwrap();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Dorsalgie".into(),
        )));
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let other = other_patient(&app);
        let _ = app.update(Message::PatientSelected(other));
        assert!(app.closing.is_none());
        assert!(app.invoices.is_empty());
        let c = &app.db.consultations_of(first).unwrap()[0];
        assert!(!c.is_closed(), "toujours en cours");
        assert_eq!(c.reason, "Dorsalgie", "la saisie est enregistrée");
    }

    #[test]
    fn cloture_en_non_facturee() {
        let mut app = app();
        configure(&mut app);
        let before = unbilled(&mut app);
        let _ = app.update(Message::NewConsultation);
        close_not_billed(&mut app, "  Séance offerte (contrôle)  ");
        assert!(
            app.closing.is_none(),
            "{:?}",
            app.closing.as_ref().map(|f| f.error.clone())
        );
        let c = &stored(&app)[0];
        assert!(c.is_closed());
        assert_eq!(c.not_billed_reason, "Séance offerte (contrôle)");
        assert!(app.invoices.is_empty());
        assert!(matches!(
            app.billing(),
            Some(Billing::NotBilled("Séance offerte (contrôle)"))
        ));
        assert_eq!(unbilled(&mut app), before, "pas dans l'alerte");
    }

    #[test]
    fn cloture_motif_obligatoire() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        for reason in ["", "   "] {
            close_not_billed(&mut app, reason);
            assert_eq!(
                app.closing.as_ref().unwrap().error.as_deref(),
                Some("Le motif de non-facturation est obligatoire.")
            );
            assert!(!stored(&app)[0].is_closed());
            let _ = app.update(Message::Billing(BillingMessage::Abort));
        }
    }

    #[test]
    fn cloture_changer_de_choix_garde_la_saisie() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::AmountChanged("45".into())));
        type_reason(&mut app, "Offerte");
        let _ = app.update(Message::Billing(BillingMessage::Choice(Choice::Billed)));
        let form = app.closing.as_ref().unwrap();
        assert_eq!(form.draft.amount, "45");
        assert_eq!(form.reason().unwrap(), "Offerte");
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        assert_eq!(app.invoices[0].amount, Amount(4500));
    }

    #[test]
    fn cloture_profil_incomplet_non_facturee_possible() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        close_not_billed(&mut app, "Séance offerte");
        assert!(stored(&app)[0].is_closed());
        assert!(app.invoices.is_empty());
    }

    #[test]
    fn facturer_une_seance_non_facturee() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        close_not_billed(&mut app, "Offerte");
        let _ = app.update(Message::Billing(BillingMessage::Decide));
        let form = app.closing.as_ref().unwrap();
        assert_eq!(form.mode, ClosingMode::Decide);
        assert_eq!(form.reason().unwrap(), "Offerte", "motif pré-rempli");
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        assert_eq!(app.invoices.len(), 1);
        let c = &stored(&app)[0];
        assert!(c.is_closed());
        assert!(c.not_billed_reason.is_empty(), "le motif est retiré");
        assert!(matches!(app.billing(), Some(Billing::Invoiced(_))));
    }

    #[test]
    fn ancienne_seance_sans_facture() {
        let mut app = app();
        configure(&mut app);
        let patient = app.selected.unwrap();
        let _ = app.update(Message::NewConsultation);
        // Clôturée avant cette fonctionnalité : ni facture, ni motif.
        let mut c = stored(&app)[0].clone();
        c.status = Status::Closed;
        app.db.update_consultation(&c).unwrap();
        app.editor = None;
        app.open_patient(patient);
        app.open_consultation(c.id.unwrap());
        let before = unbilled(&mut app);
        assert!(matches!(app.billing(), Some(Billing::Undecided)));

        let _ = app.update(Message::Billing(BillingMessage::Decide));
        type_reason(&mut app, "Contrôle gratuit");
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        assert_eq!(stored(&app)[0].not_billed_reason, "Contrôle gratuit");
        assert_eq!(unbilled(&mut app), before - 1, "sort de l'alerte");
    }

    #[test]
    fn facturee_ne_passe_pas_non_facturee() {
        let mut app = app();
        configure(&mut app);
        bill_new_consultation(&mut app);
        let _ = app.update(Message::Billing(BillingMessage::Decide));
        assert!(app.closing.is_none(), "une facture en vigueur bloque");
        let id = app.invoices[0].id.unwrap();
        let _ = app.update(Message::ConfirmCancelInvoice(id));
        assert!(matches!(app.billing(), Some(Billing::Undecided)));
        let _ = app.update(Message::Billing(BillingMessage::Decide));
        type_reason(&mut app, "Erreur de facturation");
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        assert_eq!(stored(&app)[0].not_billed_reason, "Erreur de facturation");
    }

    #[test]
    fn mode_edition() {
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Treatment, "HVLA");
        let _ = app.update(Message::Editor(EditorMessage::Close));
        let _ = app.update(Message::Billing(BillingMessage::Confirm));
        let invoice = app.invoices[0].clone();

        let _ = app.update(Message::Editor(EditorMessage::StartEdit));
        assert!(app.editor.as_ref().unwrap().is_editing());
        type_text(&mut app, TextField::Treatment, " L5");
        let _ = app.update(Message::Autosave);
        let c = &stored(&app)[0];
        assert_eq!(c.text(TextField::Treatment), "HVLA L5");
        assert!(c.is_closed(), "l'édition ne rouvre pas");
        assert!(!app.consultation_deletable());

        let _ = app.update(Message::Editor(EditorMessage::EndEdit));
        type_text(&mut app, TextField::Treatment, " !");
        let _ = app.update(Message::Autosave);
        assert_eq!(stored(&app)[0].text(TextField::Treatment), "HVLA L5");
        assert_eq!(app.invoices[0], invoice, "la facture est intacte");
    }

    #[test]
    fn quitter_termine_l_edition() {
        let mut app = app();
        let patient = app.selected.unwrap();
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Conclusion, "OK");
        close_not_billed(&mut app, "Offerte");
        let id = stored(&app)[0].id.unwrap();
        let _ = app.update(Message::Editor(EditorMessage::StartEdit));
        type_text(&mut app, TextField::Conclusion, " revu");

        let other = other_patient(&app);
        let _ = app.update(Message::PatientSelected(other));
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::ConsultationSelected(id));
        let editor = app.editor.as_ref().unwrap();
        assert!(!editor.is_editing(), "le mode édition est terminé");
        assert!(editor.read_only());
        let c = &stored(&app)[0];
        assert_eq!(c.text(TextField::Conclusion), "OK revu");
        assert!(c.is_closed());
    }

    // ───────────────────── Tampon et signature ─────────────────────

    fn image_file(app: &Osteo, name: &str, data: &[u8]) -> PathBuf {
        std::fs::create_dir_all(&app.dirs.backups).unwrap();
        let path = app.dirs.backups.join(name);
        std::fs::write(&path, data).unwrap();
        path
    }

    #[test]
    fn le_tampon_est_fige_dans_chaque_facture() {
        let mut app = app();
        configure(&mut app);
        let first = image_file(&app, "tampon.png", TINY_PNG);
        let _ = app.update(Message::ImageChosen(Slot::Stamp, Some(first)));
        let old_stamp = app.practitioner().unwrap().profile.stamp_image;
        assert!(old_stamp.is_some(), "{:?}", app.error());
        assert!(matches!(app.stamp_preview, Some(ImagePreview::Picture(_))));
        bill_new_consultation(&mut app);
        assert_eq!(app.invoices[0].snapshot.issuer.stamp_image, old_stamp);

        let second = image_file(&app, "tampon2.png", TINY_PNG);
        let _ = app.update(Message::ImageChosen(Slot::Stamp, Some(second)));
        assert_ne!(app.practitioner().unwrap().profile.stamp_image, old_stamp);
        let visuals = app.visuals(&app.invoices[0].snapshot.issuer);
        assert_eq!(visuals.stamp, app.db.image(old_stamp.unwrap()).ok());
    }

    #[test]
    fn un_fichier_qui_n_est_pas_une_image_est_refuse() {
        let mut app = app();
        let bad = image_file(&app, "notes.png", b"ceci n'est pas une image");
        let _ = app.update(Message::ImageChosen(Slot::Signature, Some(bad)));
        assert!(
            app.practitioner()
                .unwrap()
                .profile
                .signature_image
                .is_none()
        );
        assert!(app.error().unwrap_or("").contains("Signature"));
    }

    // ───────────────────── Sauvegardes ─────────────────────

    #[test]
    fn sauvegarde_au_demarrage_si_des_donnees_existent() {
        let mut db = Db::open_in_memory().unwrap();
        db.insert_demo_patients().unwrap();
        let app = Osteo::with_db(db, test_dirs());
        assert_eq!(backup::list_auto(&app.dirs.backups).len(), 1);
    }

    #[test]
    fn sauvegarde_a_la_fermeture_seulement_si_changements() {
        let mut app = app();
        let _ = app.update(Message::Settings(SettingsMessage::BackupNow));
        let before = backup::list_auto(&app.dirs.backups).len();
        let _ = app.update(Message::CloseRequested);
        assert_eq!(
            backup::list_auto(&app.dirs.backups).len(),
            before,
            "rien n'a changé"
        );

        std::thread::sleep(std::time::Duration::from_millis(1100)); // noms à la seconde
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Lombalgie".into(),
        )));
        let _ = app.update(Message::CloseRequested);
        assert_eq!(backup::list_auto(&app.dirs.backups).len(), before + 1);
    }

    #[test]
    fn creer_un_patient_non_binaire() {
        use crate::model::patient::Sex;
        use crate::ui::patient_form::Field;
        let mut app = app();
        let _ = app.update(Message::NewPatient);
        for (field, value) in [
            (Field::FamilyName, "Lambert"),
            (Field::FirstName, "Sacha"),
            (Field::BirthDate, "01/01/2000"),
        ] {
            let _ = app.update(Message::Form(FormMessage::Changed(field, value.into())));
        }
        let _ = app.update(Message::Form(FormMessage::SexPicked(Sex::NonBinary)));
        let _ = app.update(Message::Form(FormMessage::Save));
        assert!(app.form.is_none(), "{:?}", app.error());

        let in_state = app.patients.iter().find(|p| p.family_name == "Lambert");
        assert_eq!(in_state.unwrap().sex, Some(Sex::NonBinary));
        let in_db = app.db.patients().unwrap();
        let in_db = in_db.iter().find(|p| p.family_name == "Lambert").unwrap();
        assert_eq!(in_db.sex, Some(Sex::NonBinary));
        assert_eq!(in_db.sex.unwrap().label(), "Non binaire");
    }

    // ─────────── Liste des patients mise à jour sur place (spec 014) ───────────

    /// La liste en mémoire est exactement celle qu'on relirait dans la base.
    fn liste_a_jour(app: &Osteo) {
        assert_eq!(app.patients, app.db.patients().unwrap());
    }

    fn saisir_fiche(app: &mut Osteo, champs: &[(crate::ui::patient_form::Field, &str)]) {
        for (field, value) in champs {
            let _ = app.update(Message::Form(FormMessage::Changed(*field, (*value).into())));
        }
        let _ = app.update(Message::Form(FormMessage::Save));
        assert!(app.form.is_none(), "{:?}", app.error());
    }

    // ─────────── Noms écrits à la française (spec 015) ───────────

    #[test]
    fn saisie_en_minuscules_affichee_a_la_francaise() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        let _ = app.update(Message::NewPatient);
        saisir_fiche(
            &mut app,
            &[
                (Field::FamilyName, "durand"),
                (Field::FirstName, "élise"),
                (Field::BirthDate, "01/01/2000"),
            ],
        );
        let id = app
            .selected
            .expect("le dossier du nouveau patient est ouvert");
        let affiche = app.patients.iter().find(|p| p.id == Some(id)).unwrap();
        assert_eq!(affiche.display_name(), "DURAND Élise");

        // La base garde la saisie d'origine…
        let stocke = app.db.patient(id).unwrap();
        assert_eq!(
            (stocke.family_name.as_str(), stocke.first_name.as_str()),
            ("durand", "élise")
        );
        // … et le formulaire de modification la montre telle quelle.
        let _ = app.update(Message::EditPatient);
        let brouillon = app.form.as_ref().unwrap().validate().unwrap();
        assert_eq!(brouillon.family_name, "durand");
        assert_eq!(brouillon.first_name, "élise");
    }

    #[test]
    fn nom_compose_et_prenom_casse_mixte() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        let _ = app.update(Message::NewPatient);
        saisir_fiche(
            &mut app,
            &[
                (Field::FamilyName, "de la tour"),
                (Field::FirstName, "DeShawn"),
                (Field::BirthDate, "01/01/2000"),
            ],
        );
        let id = app.selected.unwrap();
        let affiche = app.patients.iter().find(|p| p.id == Some(id)).unwrap();
        assert_eq!(affiche.display_name(), "DE LA TOUR DeShawn");
    }

    #[test]
    fn ancienne_facture_inchangee_nouvelle_mise_en_forme() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        configure(&mut app);
        let _ = app.update(Message::NewPatient);
        saisir_fiche(
            &mut app,
            &[
                (Field::FamilyName, "durand"),
                (Field::FirstName, "élise"),
                (Field::BirthDate, "01/01/2000"),
            ],
        );
        bill_new_consultation(&mut app);
        let nouvelle = app
            .invoices
            .iter()
            .find(|i| i.snapshot.patient.family_name == "DURAND");
        let nouvelle = nouvelle.expect("facture émise").clone();
        assert_eq!(nouvelle.snapshot.patient.first_name, "Élise");
        assert_eq!(
            crate::mail::fill_template("Bonjour {prénom} {nom},", &nouvelle),
            "Bonjour Élise DURAND,"
        );

        // Une facture émise avant l'évolution : instantané en minuscules.
        let mut snapshot = nouvelle.snapshot.clone();
        snapshot.patient.family_name = "durand".into();
        snapshot.patient.first_name = "élise".into();
        let ancienne = app
            .db
            .issue_invoice(
                &crate::db::NewInvoice {
                    practitioner_id: nouvelle.practitioner_id,
                    cabinet_id: nouvelle.cabinet_id,
                    patient_id: nouvelle.patient_id,
                    consultation_id: None,
                    amount: nouvelle.amount,
                    payment_method: nouvelle.payment_method,
                    paid_on: None,
                    snapshot: snapshot.clone(),
                },
                nouvelle.date,
                crate::db::Numbering::from_start(1),
            )
            .unwrap();
        let _ = app.update(Message::Navigate(Page::Invoices));
        let relue = app.db.invoice(ancienne.id.unwrap()).unwrap();
        assert_eq!(relue.snapshot, snapshot, "instantané jamais réécrit");
        let visuals = app.visuals(&relue.snapshot.issuer);
        let mut temoin = relue.clone();
        temoin.snapshot = snapshot;
        assert_eq!(
            pdf::render(&relue, None, &visuals).unwrap(),
            pdf::render(&temoin, None, &visuals).unwrap(),
            "le PDF reprend l'instantané tel quel"
        );
        // Seule la liste à l'écran le met en forme.
        assert_eq!(relue.patient_name(), "DURAND Élise");
    }

    #[test]
    fn creation_patient_liste_a_jour_sans_relecture() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        let count = app.patients.len();
        let _ = app.update(Message::NewPatient);
        saisir_fiche(
            &mut app,
            &[
                (Field::FamilyName, "Durand"),
                (Field::FirstName, "Élise"),
                (Field::BirthDate, "01/01/2000"),
            ],
        );
        assert_eq!(app.patients.len(), count + 1);
        assert!(app.patients.iter().any(|p| p.first_name == "Élise"));
        liste_a_jour(&app);
    }

    #[test]
    fn renommage_patient_replace_dans_l_ordre() {
        use crate::ui::patient_form::Field;
        let mut app = app();
        let id = app.selected.unwrap();
        let _ = app.update(Message::EditPatient);
        saisir_fiche(&mut app, &[(Field::FamilyName, "Aaron")]);
        assert_eq!(app.patients[0].id, Some(id), "rangé en tête de liste");
        liste_a_jour(&app);

        let _ = app.update(Message::EditPatient);
        saisir_fiche(&mut app, &[(Field::FamilyName, "Zola")]);
        liste_a_jour(&app);
    }

    #[test]
    fn antecedents_enregistres_liste_a_jour() {
        let mut app = app();
        let id = app.selected.unwrap();
        let _ = app.update(Message::TabSelected(Tab::History));
        let _ = app.update(Message::EditHistory);
        for ch in "Appendicectomie".chars() {
            let _ = app.update(Message::History(HistoryMessage::Edit(
                crate::model::patient::HistoryField::Surgical,
                Action::Edit(Edit::Insert(ch)),
            )));
        }
        let _ = app.update(Message::History(HistoryMessage::Save));
        assert!(app.history_form.is_none(), "{:?}", app.error());
        let patient = app.patients.iter().find(|p| p.id == Some(id)).unwrap();
        assert!(format!("{patient:?}").contains("Appendicectomie"));
        liste_a_jour(&app);
    }

    #[test]
    fn suppression_patient_retire_partout() {
        let mut app = app();
        let id = app.selected.unwrap();
        // Une séance, pour vérifier les dernières visites et les compteurs.
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Treatment, "Manip");
        app.reload_last_visits();
        assert!(app.consultation_counts.contains_key(&id));
        assert!(app.last_visits.contains_key(&id));
        app.recent.insert(0, id);
        let name = selected_family_name(&app);
        ask_delete(&mut app, &name);
        let _ = app.update(Message::DeletePatient(DeleteMessage::Confirm));
        assert!(app.delete_form.is_none(), "{:?}", app.error());

        liste_a_jour(&app);
        assert!(!app.last_visits.contains_key(&id));
        assert!(!app.consultation_counts.contains_key(&id));
        assert!(!app.recent.contains(&id));
        assert_eq!(app.last_visits, app.db.last_visits().unwrap());
    }

    #[test]
    fn exporter_puis_restaurer() {
        let mut app = app();
        let file = app.dirs.backups.join("export-manuel");
        let _ = app.update(Message::ExportTo(Some(file.clone())));
        let file = file.with_extension(backup::EXTENSION);
        assert!(file.exists(), "{:?}", app.error());
        let count = app.patients.len();

        let _ = app.update(Message::NewPatient);
        for (field, value) in [
            (crate::ui::patient_form::Field::FamilyName, "Nouveau"),
            (crate::ui::patient_form::Field::FirstName, "Patient"),
            (crate::ui::patient_form::Field::BirthDate, "01/01/2000"),
        ] {
            let _ = app.update(Message::Form(FormMessage::Changed(field, value.into())));
        }
        let _ = app.update(Message::Form(FormMessage::Save));
        assert_eq!(app.patients.len(), count + 1);

        let _ = app.update(Message::Navigate(Page::Settings));
        let _ = app.update(Message::RestoreChosen(Some(file)));
        assert!(app.restore_candidate.is_some(), "{:?}", app.error());
        let _ = app.update(Message::Settings(SettingsMessage::ConfirmRestore));
        assert_eq!(app.patients.len(), count, "{:?}", app.error());
        assert!(
            matches!(app.screen, Screen::Login(_)),
            "reconnexion après restauration"
        );
    }

    #[test]
    fn restaurer_un_mauvais_fichier_ne_change_rien() {
        let mut app = app();
        std::fs::create_dir_all(&app.dirs.backups).unwrap();
        let file = app.dirs.backups.join("faux.osteo");
        std::fs::write(
            &file,
            "pas une base de données, mais un texte suffisamment long",
        )
        .unwrap();
        let _ = app.update(Message::RestoreChosen(Some(file)));
        assert!(app.restore_candidate.is_none());
        assert!(app.error().unwrap_or("").contains("pas une sauvegarde"));
    }

    // ─────────────────────── Documents du patient ───────────────────────

    const PDF: &[u8] = b"%PDF-1.7 compte rendu";

    /// Un patient ouvert sur l'onglet « Documents ».
    fn documents_tab() -> Osteo {
        let mut app = app();
        let _ = app.update(Message::TabSelected(Tab::Documents));
        app
    }

    /// Choisit un fichier (comme le dialogue) puis enregistre le formulaire.
    fn add_document(app: &mut Osteo, file_name: &str, data: &[u8]) {
        let _ = app.update(Message::DocumentPicked(Some((
            file_name.into(),
            data.to_vec(),
        ))));
        let _ = app.update(Message::Document(DocumentMessage::Save));
    }

    #[test]
    fn ajouter_un_document() {
        let mut app = documents_tab();
        assert!(app.documents.is_empty());

        let _ = app.update(Message::DocumentPicked(Some((
            "radio lombaire.pdf".into(),
            PDF.to_vec(),
        ))));
        assert!(app.document_form.is_some(), "le formulaire s'ouvre");
        let _ = app.update(Message::Document(DocumentMessage::Date(
            "12/03/2026".into(),
        )));
        let _ = app.update(Message::Document(DocumentMessage::Save));
        assert!(app.document_form.is_none(), "fermé après l'enregistrement");

        let d = &app.documents[0];
        assert_eq!(d.name, "radio lombaire", "nom proposé : celui du fichier");
        assert_eq!(d.date, NaiveDate::from_ymd_opt(2026, 3, 12).unwrap());
        assert_eq!(d.added_by, app.practitioner_id());
        assert_eq!(app.db.documents(app.selected.unwrap()).unwrap().len(), 1);
    }

    #[test]
    fn date_du_jour_par_defaut() {
        let mut app = documents_tab();
        add_document(&mut app, "scan.png", TINY_PNG);
        assert_eq!(app.documents[0].date, Local::now().date_naive());
    }

    #[test]
    fn fichiers_refuses_sans_formulaire() {
        let mut app = documents_tab();
        let _ = app.update(Message::DocumentPicked(Some((
            "lettre.docx".into(),
            b"PK\x03\x04".to_vec(),
        ))));
        assert!(app.document_form.is_none());
        assert!(
            app.error()
                .is_some_and(|e| e.contains("format non reconnu"))
        );

        let mut huge = PDF.to_vec();
        huge.resize(document::MAX_SIZE + 1, 0);
        let _ = app.update(Message::DocumentPicked(Some(("gros.pdf".into(), huge))));
        assert!(app.document_form.is_none());
        assert!(app.error().is_some_and(|e| e.contains("20 Mo")));

        // Dialogue fermé sans choisir : rien ne se passe.
        app.toasts.clear();
        let _ = app.update(Message::DocumentPicked(None));
        assert!(app.document_form.is_none() && app.error().is_none());
        assert!(app.documents.is_empty());
    }

    #[test]
    fn nom_vide_refuse() {
        let mut app = documents_tab();
        let _ = app.update(Message::DocumentPicked(Some((
            "radio.pdf".into(),
            PDF.to_vec(),
        ))));
        let _ = app.update(Message::Document(DocumentMessage::Name(" ".into())));
        let _ = app.update(Message::Document(DocumentMessage::Save));
        let form = app
            .document_form
            .as_ref()
            .expect("le formulaire reste ouvert");
        assert_eq!(form.error.as_deref(), Some("Le nom est obligatoire."));
        assert!(app.documents.is_empty());
    }

    #[test]
    fn ajout_abandonne() {
        let mut app = documents_tab();
        let _ = app.update(Message::DocumentPicked(Some((
            "radio.pdf".into(),
            PDF.to_vec(),
        ))));
        let _ = app.update(Message::Document(DocumentMessage::Cancel));
        assert!(app.document_form.is_none());
        assert!(app.documents.is_empty());

        // Changer de patient pendant un ajout n'enregistre rien.
        let first = app.selected.unwrap();
        let _ = app.update(Message::DocumentPicked(Some((
            "radio.pdf".into(),
            PDF.to_vec(),
        ))));
        let other = app
            .patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&id| id != first)
            .unwrap();
        let _ = app.update(Message::PatientSelected(other));
        assert!(app.document_form.is_none());
        assert!(app.db.documents(first).unwrap().is_empty());

        // Changer d'onglet non plus.
        let _ = app.update(Message::DocumentPicked(Some((
            "radio.pdf".into(),
            PDF.to_vec(),
        ))));
        let _ = app.update(Message::TabSelected(Tab::Informations));
        assert!(app.document_form.is_none());
        assert!(app.db.documents(other).unwrap().is_empty());
    }

    #[test]
    fn liste_du_patient_ouvert() {
        let mut app = documents_tab();
        add_document(&mut app, "ancien.pdf", PDF);
        let _ = app.update(Message::EditDocument(app.documents[0].id));
        let _ = app.update(Message::Document(DocumentMessage::Date(
            "01/02/2026".into(),
        )));
        let _ = app.update(Message::Document(DocumentMessage::Save));
        add_document(&mut app, "recent.pdf", PDF);
        let names: Vec<&str> = app.documents.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["recent", "ancien"], "le plus récent en tête");

        // Un autre patient a sa propre liste, vide.
        let first = app.selected.unwrap();
        let other = app
            .patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&id| id != first)
            .unwrap();
        let _ = app.update(Message::PatientSelected(other));
        assert!(app.documents.is_empty());
        let _ = app.update(Message::PatientSelected(first));
        assert_eq!(app.documents.len(), 2);
    }

    #[test]
    fn copie_ouverte_identique() {
        let mut app = documents_tab();
        add_document(&mut app, "photo.png", TINY_PNG);
        let id = app.documents[0].id;
        let path = app.write_document_copy(id).unwrap();
        assert!(
            path.starts_with(&app.dirs.documents),
            "jamais dans les dossiers de l'utilisateur"
        );
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(std::fs::read(&path).unwrap(), TINY_PNG);
        // Une seconde ouverture écrase la copie sans erreur.
        assert_eq!(app.write_document_copy(id).unwrap(), path);
    }

    #[test]
    fn modifier_un_document() {
        let mut app = documents_tab();
        add_document(&mut app, "radio.pdf", PDF);
        let id = app.documents[0].id;
        let _ = app.update(Message::EditDocument(id));
        let _ = app.update(Message::Document(DocumentMessage::Name(
            "Radio lombaire".into(),
        )));
        let _ = app.update(Message::Document(DocumentMessage::Date(
            "05/01/2026".into(),
        )));
        let _ = app.update(Message::Document(DocumentMessage::Save));

        let d = &app.documents[0];
        assert_eq!((d.id, d.name.as_str()), (id, "Radio lombaire"));
        assert_eq!(d.date, NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
        assert_eq!(
            app.db.document_data(id).unwrap().data,
            PDF,
            "le fichier n'a pas changé"
        );
    }

    #[test]
    fn supprimer_apres_confirmation() {
        let mut app = documents_tab();
        add_document(&mut app, "a.pdf", PDF);
        add_document(&mut app, "b.pdf", PDF);
        let id = app.documents[0].id;

        let _ = app.update(Message::AskDeleteDocument(id));
        let _ = app.update(Message::AbortDeleteDocument);
        assert_eq!(app.documents.len(), 2, "« Annuler » garde le document");

        // Changer d'onglet efface la demande de confirmation.
        let _ = app.update(Message::AskDeleteDocument(id));
        let _ = app.update(Message::TabSelected(Tab::Informations));
        assert_eq!(app.confirm_delete_document, None);

        let _ = app.update(Message::TabSelected(Tab::Documents));
        let _ = app.update(Message::AskDeleteDocument(id));
        let _ = app.update(Message::ConfirmDeleteDocument(id));
        assert_eq!(app.confirm_delete_document, None);
        assert_eq!(app.documents.len(), 1);
        assert!(app.documents.iter().all(|d| d.id != id));
    }

    // ─────────────────────── Import LibreOsteo ───────────────────────

    use crate::import::test_base::{InvoiceRow, TestBase};
    use crate::ui::dashboard::PendingList;
    use chrono::Datelike;

    /// Premier démarrage fait (Camille Dupont, Cabinet Bellecour), sans patient.
    fn empty_app() -> Osteo {
        let mut app = Osteo::with_db(Db::open_in_memory().unwrap(), test_dirs());
        first_run(&mut app);
        app
    }

    /// Une base LibreOsteo : Camille Dupont et Alex Moreau, 2 patients,
    /// 2 consultations, et des factures datées de `year`.
    fn libreosteo_base(name: &str, year: i32) -> TestBase {
        let base = TestBase::new(name);
        let camille = base.user("Camille", "Dupont");
        let alex = base.user("Alex", "Moreau");
        let office = base.office("Cabinet Bellecour", "Lyon", "12345678900012");
        let lea = base.patient("Martin", "Léa", "1985-04-12");
        let tom = base.patient("Bernard", "Tom", "1990-06-01");
        let date = format!("{year}-02-01 10:00:00");
        let e1 = base.examination(lea, camille, office, &date, "Lombalgie");
        let e2 = base.examination(tom, alex, office, &date, "Cervicalgie");
        let f1 = base.invoice(&InvoiceRow {
            number: "F10233",
            date: &date,
            ..Default::default()
        });
        base.link_invoice(e1, f1);
        let f2 = base.invoice(&InvoiceRow {
            number: "F10234",
            date: &date,
            therapeut_id: alex,
            patient_family_name: "Bernard",
            patient_first_name: "Tom",
            ..Default::default()
        });
        base.link_invoice(e2, f2);
        base
    }

    /// Parcours complet jusqu'au résumé, l'analyse étant faite ici même.
    fn import_until_summary(app: &mut Osteo, base: &TestBase) {
        let _ = app.update(Message::Settings(SettingsMessage::StartImport));
        assert!(matches!(app.import, Some(ImportScreen::ChooseSource)));
        let _ = app.update(Message::ImportFolderChosen(Some(base.path().to_path_buf())));
        assert!(matches!(app.import, Some(ImportScreen::Analyzing(_))));
        let plan = import::libreosteo::analyze(base.path()).map(Arc::new);
        let _ = app.update(Message::ImportAnalyzed(plan));
        assert!(matches!(app.import, Some(ImportScreen::Summary { .. })));
    }

    #[test]
    fn import_refuse_si_osteo_contient_des_patients() {
        let mut app = app();
        let _ = app.update(Message::Settings(SettingsMessage::StartImport));
        assert!(app.import.is_none());
        assert!(
            app.error()
                .is_some_and(|e| e.contains("sans patient ni facture"))
        );
    }

    #[test]
    fn import_parcours_complet() {
        let mut app = empty_app();
        let base = libreosteo_base("parcours", 2026);
        let _ = app.update(Message::Settings(SettingsMessage::StartImport));
        let _ = app.update(Message::ImportFolderChosen(None));
        assert!(
            matches!(app.import, Some(ImportScreen::ChooseSource)),
            "dialogue fermé : on reste au choix"
        );

        import_until_summary(&mut app, &base);
        assert!(
            app.db.is_empty_for_import().unwrap(),
            "rien n'est écrit avant la confirmation"
        );
        // Le praticien connecté (Camille Dupont) est reconnu.
        match &app.import {
            Some(ImportScreen::Summary { options, plan, .. }) => {
                let camille = plan
                    .practitioners
                    .iter()
                    .find(|p| p.practitioner.family_name == "Dupont")
                    .unwrap();
                assert_eq!(options.link_current_to, Some(camille.source_id));
            }
            _ => unreachable!(),
        }

        let _ = app.update(Message::Import(ImportMessage::Confirm));
        assert!(matches!(app.import, Some(ImportScreen::Done(_))));
        assert_eq!(app.patients.len(), 2);
        let backups: Vec<String> = std::fs::read_dir(&app.dirs.backups)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        assert!(
            backups.iter().any(|n| n.starts_with("avant-import-")),
            "{backups:?}"
        );
        // Le praticien connecté voit ses factures LibreOsteo.
        let numbers: Vec<String> = app.invoices.iter().map(|i| i.number()).collect();
        assert_eq!(numbers, ["F10233"]);

        let _ = app.update(Message::Import(ImportMessage::Close));
        assert!(app.import.is_none());
    }

    #[test]
    fn import_annule_ou_en_erreur() {
        let mut app = empty_app();
        let base = libreosteo_base("annule", 2026);
        import_until_summary(&mut app, &base);
        let _ = app.update(Message::Import(ImportMessage::Close));
        assert!(app.import.is_none());
        assert!(app.db.is_empty_for_import().unwrap());

        let _ = app.update(Message::Settings(SettingsMessage::StartImport));
        let _ = app.update(Message::ImportFolderChosen(Some(base.path().to_path_buf())));
        let _ = app.update(Message::ImportAnalyzed(Err(
            "Ce dossier ne contient pas de base LibreOsteo (db.sqlite3).".into(),
        )));
        assert!(matches!(&app.import, Some(ImportScreen::Failed(m)) if m.contains("db.sqlite3")));
    }

    /// Émet une facture pour le premier patient, et renvoie son numéro.
    fn bill_first_patient(app: &mut Osteo) -> String {
        configure(app);
        let id = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(id));
        bill_new_consultation(app);
        app.invoices
            .iter()
            .find(|i| i.snapshot.original_number.is_none())
            .expect("facture émise")
            .number()
    }

    #[test]
    fn import_numerotation_reprise() {
        let year = Local::now().year();
        let mut app = empty_app();
        let base = libreosteo_base("reprise", year);
        import_until_summary(&mut app, &base);
        let _ = app.update(Message::Import(ImportMessage::Confirm));
        assert_eq!(bill_first_patient(&mut app), format!("{year}-10235"));
        let numbers: Vec<String> = app
            .db
            .invoices()
            .unwrap()
            .iter()
            .map(|i| i.number())
            .collect();
        let mut unique = numbers.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), numbers.len(), "aucun doublon : {numbers:?}");
    }

    #[test]
    fn import_d_une_base_de_l_an_dernier() {
        let year = Local::now().year();
        let mut app = empty_app();
        let base = libreosteo_base("an-dernier", year - 1);
        import_until_summary(&mut app, &base);
        let _ = app.update(Message::Import(ImportMessage::Confirm));
        assert_eq!(bill_first_patient(&mut app), format!("{year}-0001"));
    }

    #[test]
    fn import_les_autres_praticiens_se_connectent() {
        let mut app = empty_app();
        let base = libreosteo_base("connexion", 2026);
        import_until_summary(&mut app, &base);
        let _ = app.update(Message::Import(ImportMessage::Confirm));
        let _ = app.update(Message::Lock);
        assert_eq!(app.practitioners.len(), 2, "Camille (associée) et Alex");
        let alex = app
            .practitioners
            .iter()
            .find(|p| p.family_name == "Moreau")
            .unwrap();
        assert!(!alex.has_password);
        let alex = alex.id.unwrap();

        let _ = app.update(Message::Auth(AuthMessage::LoginSelect(alex)));
        let _ = app.update(Message::Auth(AuthMessage::LoginPassword(
            "secret123".into(),
        )));
        let _ = app.update(Message::Auth(AuthMessage::LoginConfirm("secret123".into())));
        let _ = app.update(Message::Auth(AuthMessage::LoginSubmit));
        if let Screen::Login(form) = &app.screen {
            panic!("connexion refusée : {:?}", form.error);
        }
        assert!(app.db.check_password(alex, "secret123").unwrap());
        let numbers: Vec<String> = app.invoices.iter().map(|i| i.number()).collect();
        assert_eq!(numbers, ["F10234"], "il ne voit que ses factures");
    }

    #[test]
    fn ouvrir_une_consultation_en_cours_depuis_le_tableau_de_bord() {
        let mut app = app();
        let patient = app.selected.unwrap();
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
            "Lombalgie".into(),
        )));
        let consultation = app.editor.as_ref().unwrap().id().unwrap();
        let _ = app.update(Message::Navigate(Page::Dashboard));

        let pending = &app.dashboard.stats.todo.in_progress_list;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].visit.id, consultation);
        assert!(!pending[0].patient.is_empty(), "nom du patient affiché");

        let _ = app.update(Message::Dashboard(DashboardMessage::Toggle(
            PendingList::InProgress,
        )));
        assert_eq!(app.dashboard.open, Some(PendingList::InProgress));
        let _ = app.update(Message::Dashboard(DashboardMessage::Toggle(
            PendingList::InProgress,
        )));
        assert_eq!(app.dashboard.open, None, "second clic : replié");

        // Ailleurs dans l'application, puis clic sur la séance.
        let other = app
            .patients
            .iter()
            .filter_map(|p| p.id)
            .find(|&id| id != patient)
            .unwrap();
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::PatientSelected(other));
        let _ = app.update(Message::Navigate(Page::Dashboard));
        let _ = app.update(Message::Dashboard(DashboardMessage::OpenConsultation {
            patient,
            consultation,
        }));
        assert_eq!(app.page, Page::Patients);
        assert_eq!(app.selected, Some(patient));
        assert_eq!(app.tab, Tab::Consultations);
        assert_eq!(app.editor.as_ref().and_then(|e| e.id()), Some(consultation));
    }

    // ─────────────────────── Tab / Maj+Tab ───────────────────────

    #[test]
    fn tab_ne_change_rien_d_autre_que_le_focus() {
        let mut app = app();
        let _ = app.update(Message::NewConsultation);
        let (page, selected, editor) = (
            app.page,
            app.selected,
            app.editor.as_ref().and_then(|e| e.id()),
        );
        let _ = app.update(Message::FocusNext);
        let _ = app.update(Message::FocusPrevious);
        assert_eq!(app.page, page);
        assert_eq!(app.selected, selected);
        assert_eq!(app.editor.as_ref().and_then(|e| e.id()), editor);
    }

    #[test]
    fn consultation_importee_modifiable_sans_balises() {
        let mut app = empty_app();
        let base = libreosteo_base("html", 2026);
        base.exec(
            "UPDATE libreosteoweb_examination SET status = 0,
                reason_description = '<div>Douleur lombaire<br>depuis 3&nbsp;jours</div>'
             WHERE reason = 'Lombalgie'",
            &[],
        );
        import_until_summary(&mut app, &base);
        let _ = app.update(Message::Import(ImportMessage::Confirm));
        let lea = app
            .patients
            .iter()
            .find(|p| p.family_name == "Martin")
            .unwrap()
            .id
            .unwrap();
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::PatientSelected(lea));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        // La consultation en cours est rouverte : on ajoute une phrase à la fin.
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Anamnesis,
            Action::Move(iced::widget::text_editor::Motion::DocumentEnd),
        )));
        type_text(&mut app, TextField::Anamnesis, "\nMieux ce matin.");
        let _ = app.update(Message::Autosave);

        let text = stored(&app)[0].text(TextField::Anamnesis).to_string();
        assert_eq!(text, "Douleur lombaire\ndepuis 3 jours\nMieux ce matin.");
        assert!(!text.contains('<') && !text.contains("&nbsp;"));
    }

    // ─────────────────────── Factures : période et export ───────────────────────

    /// Une application avec trois factures émises aujourd'hui : une réglée,
    /// deux à encaisser.
    fn app_with_invoices() -> Osteo {
        let mut app = app();
        configure(&mut app);
        for _ in 0..3 {
            bill_new_consultation(&mut app);
        }
        for i in app.invoices.clone().iter().skip(1) {
            app.db
                .set_payment(i.id.unwrap(), i.payment_method, None)
                .unwrap();
        }
        app.reload_invoices();
        let _ = app.update(Message::Navigate(Page::Invoices));
        app
    }

    #[test]
    fn factures_periode() {
        let mut app = app_with_invoices();
        let today = Local::now().date_naive();
        let s = &app.invoice_selection;
        assert_eq!(s.period.kind, PeriodKind::Month);
        assert!(s.period.contains(today));
        assert_eq!(s.apply(&app.invoices).len(), 3);

        let _ = app.update(Message::InvoicePeriodShift(-1));
        assert!(!app.invoice_selection.period.contains(today));
        assert!(app.invoice_selection.apply(&app.invoices).is_empty());
        let _ = app.update(Message::InvoicePeriodToday);
        assert!(app.invoice_selection.period.contains(today));

        let _ = app.update(Message::InvoicePeriodKind(PeriodKind::Year));
        assert_eq!(app.invoice_selection.period.kind, PeriodKind::Year);

        // Personnalisée : le calendrier s'ouvre, la période change au 2e clic.
        let _ = app.update(Message::InvoicePeriodKind(PeriodKind::Custom));
        assert!(app.calendar.open);
        assert_eq!(app.invoice_selection.period.kind, PeriodKind::Year);
        let yesterday = today.pred_opt().unwrap();
        let _ = app.update(Message::Calendar(CalendarMessage::Pick(today)));
        let _ = app.update(Message::Calendar(CalendarMessage::Pick(yesterday)));
        assert!(!app.calendar.open);
        assert_eq!(
            app.invoice_selection.period,
            InvoicePeriod::custom(yesterday, today)
        );
        assert_eq!(app.invoice_selection.apply(&app.invoices).len(), 3);
    }

    #[test]
    fn factures_filtres_exclusifs() {
        let mut app = app_with_invoices();
        let _ = app.update(Message::InvoiceFilter(Filter::Unpaid));
        assert_eq!(app.invoice_selection.apply(&app.invoices).len(), 2);
        let _ = app.update(Message::CashedOnly(true));
        assert_eq!(app.invoice_selection.filter, Filter::All);
        assert_eq!(
            app.invoice_selection.apply(&app.invoices).len(),
            1,
            "seule la réglée"
        );
        let _ = app.update(Message::InvoiceFilter(Filter::Unpaid));
        assert!(!app.invoice_selection.cashed_only);
    }

    #[test]
    fn factures_export_csv() {
        let mut app = app_with_invoices();
        let dir = app.dirs.backups.clone();
        std::fs::create_dir_all(&dir).unwrap();

        // Sans extension : « .csv » est ajouté ; pas de fichier temporaire restant.
        let _ = app.update(Message::CsvSaveTo(Some(dir.join("novembre")), false));
        let path = dir.join("novembre.csv");
        let written = std::fs::read_to_string(&path).unwrap();
        let rows = app.invoice_selection.apply(&app.invoices);
        assert_eq!(written, invoicing::csv::to_csv(&rows, &app.invoices, false));
        assert!(!dir.join("novembre.csv.tmp").exists());
        assert!(
            app.notice()
                .is_some_and(|n| n.contains("Export enregistré"))
        );

        // Anonymisé : le nom du patient n'apparaît pas.
        let name = app.invoices[0].snapshot.patient.family_name.clone();
        assert!(written.contains(&name));
        let _ = app.update(Message::CsvSaveTo(Some(dir.join("anonyme.csv")), true));
        let anonymous = std::fs::read_to_string(dir.join("anonyme.csv")).unwrap();
        assert!(!anonymous.contains(&name));
        assert!(anonymous.contains("Patient 001"));

        // Période vide : rien à exporter.
        app.toasts.clear();
        let _ = app.update(Message::InvoicePeriodShift(-1));
        let _ = app.update(Message::ExportCsv { anonymized: false });
        assert_eq!(
            app.notice(),
            Some("Aucune facture à exporter sur cette période.")
        );
    }

    #[test]
    fn factures_a_encaisser_depuis_le_tableau_de_bord() {
        let mut app = app_with_invoices();
        let _ = app.update(Message::InvoicePeriodShift(-1));
        let _ = app.update(Message::Dashboard(DashboardMessage::ShowUnpaid));
        assert_eq!(app.invoice_selection.filter, Filter::Unpaid);
        assert_eq!(
            app.invoice_selection.apply(&app.invoices).len(),
            2,
            "toutes les impayées, même hors du mois choisi"
        );
    }

    // ─────────────────────── Envoi des factures par e-mail ───────────────────────

    /// Mon profil → E-mail d'envoi : une adresse Gmail et son mot de passe.
    fn connect_mail(app: &mut Osteo) {
        let _ = app.update(Message::Navigate(Page::Profile));
        for (field, value) in [
            (ProfileField::MailAddress, "camille@gmail.com"),
            (ProfileField::MailPassword, "mot-de-passe-appli"),
        ] {
            let _ = app.update(Message::Profile(ProfileMessage::Changed(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Mail)));
    }

    #[test]
    fn envoi_reglages_messagerie() {
        let mut app = app();
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::Changed(
            ProfileField::MailAddress,
            "camille@gmail.com".into(),
        )));
        // Serveur Gmail proposé, identifiant = adresse.
        connect_mail(&mut app);
        let me = app.practitioner_id().unwrap();
        let stored = app.db.practitioner(me).unwrap().profile.mail;
        assert_eq!((stored.host.as_str(), stored.port), ("smtp.gmail.com", 587));
        assert_eq!(stored.security, mail::Security::StartTls);
        assert_eq!(stored.username, "camille@gmail.com");
        assert_eq!(stored.from_name, "Camille DUPONT");
        // Mot de passe : dans le trousseau, jamais dans la base.
        assert_eq!(
            app.secrets.get(&stored.secret_key()).unwrap().as_deref(),
            Some("mot-de-passe-appli")
        );
        let raw: String = app
            .db
            .conn_for_tests()
            .query_row(
                "SELECT profile FROM practitioners WHERE id = ?1",
                [me],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!raw.contains("mot-de-passe-appli"));
        assert!(app.profile_form.as_ref().unwrap().mail_password_known);

        // E-mail d'essai : envoyé à sa propre adresse, « vérifiée ».
        let _ = app.update(Message::Profile(ProfileMessage::MailTest));
        let sent = app.fake_mailer.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            (sent[0].0.as_str(), sent[0].1.to.as_str()),
            ("mot-de-passe-appli", "camille@gmail.com")
        );
        assert!(
            app.practitioner()
                .unwrap()
                .profile
                .mail
                .verified_at
                .is_some()
        );

        // Essai refusé : message clair, pas de nouvelle vérification.
        app.fake_mailer.fail_with(Some(MailError::Auth));
        let _ = app.update(Message::Profile(ProfileMessage::MailTest));
        let note = app
            .profile_form
            .as_ref()
            .unwrap()
            .mail_note
            .clone()
            .unwrap();
        assert!(!note.0 && note.1.contains("mot de passe d'application"));

        // Déconnexion : réglages vidés, mot de passe effacé du trousseau.
        let _ = app.update(Message::Profile(ProfileMessage::MailForget));
        assert!(!app.practitioner().unwrap().profile.mail.is_configured());
        assert_eq!(app.secrets.get(&stored.secret_key()).unwrap(), None);
    }

    #[test]
    fn envoi_facture_par_email() {
        let mut app = app();
        configure(&mut app);
        // Sans messagerie : message d'aide.
        bill_new_consultation(&mut app);
        let id = app.invoices[0].id.unwrap();
        let _ = app.update(Message::OpenSendInvoice(id));
        assert!(app.send_form.is_none());
        assert_eq!(
            app.error(),
            Some("Connectez d'abord votre messagerie dans Mon profil.")
        );
        app.toasts.clear();

        connect_mail(&mut app);
        let _ = app.update(Message::Navigate(Page::Invoices));
        let _ = app.update(Message::OpenSendInvoice(id));
        let form = app.send_form.as_ref().expect("fenêtre ouverte");
        let invoice = app.invoices[0].clone();
        assert_eq!(
            form.subject,
            format!("Votre facture n° {}", invoice.number())
        );
        assert!(
            form.body
                .text()
                .starts_with(&format!("Bonjour {},", invoice.snapshot.patient.first_name))
        );
        assert!(!form.ask_password, "mot de passe déjà au trousseau");
        // Le patient de démonstration n'a pas forcément d'adresse : on en saisit une.
        let _ = app.update(Message::SendForm(SendMessage::To("pas une adresse".into())));
        assert!(!app.send_form.as_ref().unwrap().can_send());
        let _ = app.update(Message::SendForm(SendMessage::To("lea@example.fr".into())));
        let _ = app.update(Message::SendForm(SendMessage::SaveAddress(true)));
        let _ = app.update(Message::SendForm(SendMessage::Send));

        // Parti avec le PDF identique au bouton « PDF », fenêtre fermée.
        let sent = app.fake_mailer.sent();
        let mail = &sent.last().unwrap().1;
        assert_eq!(mail.to, "lea@example.fr");
        assert_eq!(
            mail.attachment_name,
            format!("Facture {}.pdf", invoice.number())
        );
        let visuals = app.visuals(&invoice.snapshot.issuer);
        assert_eq!(mail.pdf, pdf::render(&invoice, None, &visuals).unwrap());
        assert!(app.send_form.is_none());
        assert!(app.notice().is_some_and(|n| n.contains("lea@example.fr")));
        // Adresse enregistrée dans la fiche du patient.
        let patient = app
            .patients
            .iter()
            .find(|p| p.id == Some(invoice.patient_id))
            .unwrap();
        assert_eq!(patient.email, "lea@example.fr");
        liste_a_jour(&app);
        assert!(matches!(
            app.email_statuses.get(&id),
            Some(EmailStatus::Sent(_))
        ));
    }

    #[test]
    fn envoi_echec_puis_renvoi() {
        let mut app = app();
        configure(&mut app);
        connect_mail(&mut app);
        bill_new_consultation(&mut app);
        let id = app.invoices[0].id.unwrap();

        app.fake_mailer.fail_with(Some(MailError::Connection));
        let _ = app.update(Message::OpenSendInvoice(id));
        let _ = app.update(Message::SendForm(SendMessage::To("lea@example.fr".into())));
        let _ = app.update(Message::SendForm(SendMessage::Send));
        let form = app.send_form.as_ref().expect("la fenêtre reste ouverte");
        assert!(
            form.error
                .as_deref()
                .is_some_and(|e| e.contains("connexion Internet"))
        );
        assert!(!form.sending);
        assert_eq!(form.history.len(), 1);
        assert!(matches!(
            app.email_statuses.get(&id),
            Some(EmailStatus::Failed(_))
        ));

        app.fake_mailer.fail_with(None);
        let _ = app.update(Message::SendForm(SendMessage::Send));
        assert!(app.send_form.is_none());
        assert!(matches!(
            app.email_statuses.get(&id),
            Some(EmailStatus::Sent(_))
        ));

        // Conservé après verrouillage et reconnexion.
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert!(matches!(
            app.email_statuses.get(&id),
            Some(EmailStatus::Sent(_))
        ));
        assert_eq!(app.db.invoice_email_history(id).unwrap().len(), 2);
    }

    #[test]
    fn envoi_mot_de_passe_absent_du_trousseau() {
        let mut app = app();
        configure(&mut app);
        connect_mail(&mut app);
        bill_new_consultation(&mut app);
        let key = app.practitioner().unwrap().profile.mail.secret_key();
        app.secrets.delete(&key).unwrap();
        let id = app.invoices[0].id.unwrap();
        let _ = app.update(Message::OpenSendInvoice(id));
        assert!(app.send_form.as_ref().unwrap().ask_password);
        let _ = app.update(Message::SendForm(SendMessage::To("lea@example.fr".into())));
        assert!(
            !app.send_form.as_ref().unwrap().can_send(),
            "mot de passe requis"
        );
        let _ = app.update(Message::SendForm(SendMessage::Password("nouveau".into())));
        let _ = app.update(Message::SendForm(SendMessage::Send));
        assert!(app.send_form.is_none());
        assert_eq!(
            app.secrets.get(&key).unwrap().as_deref(),
            Some("nouveau"),
            "rangé au trousseau après succès"
        );
        // Échap ferme la fenêtre.
        let _ = app.update(Message::OpenSendInvoice(id));
        let _ = app.update(Message::Escape);
        assert!(app.send_form.is_none());
    }

    #[test]
    fn envoi_modele_personnalise() {
        let mut app = app();
        configure(&mut app);
        connect_mail(&mut app);
        bill_new_consultation(&mut app);
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::Changed(
            ProfileField::MailSubject,
            "Facture {numéro} — {nom}".into(),
        )));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Mail)));
        let id = app.invoices[0].id.unwrap();
        let invoice = app.invoices[0].clone();
        let _ = app.update(Message::OpenSendInvoice(id));
        assert_eq!(
            app.send_form.as_ref().unwrap().subject,
            format!(
                "Facture {} — {}",
                invoice.number(),
                invoice.snapshot.patient.family_name
            )
        );
        // Retour au modèle par défaut.
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::Profile(ProfileMessage::MailResetTemplate));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Mail)));
        assert_eq!(
            app.practitioner().unwrap().profile.mail.subject_template,
            mail::DEFAULT_SUBJECT
        );
    }

    // ─────────────── Onglet « Factures » du patient et pagination ───────────────

    use crate::invoicing::PageSize;

    /// Ajoute une collègue (Inès Moreau, même cabinet, son propre SIRET),
    /// la connecte et complète son profil. Renvoie son identifiant.
    fn login_colleague(app: &mut Osteo) -> i64 {
        let _ = app.update(Message::Navigate(Page::Settings));
        for (field, value) in [
            (NewPractitionerField::FirstName, "Inès"),
            (NewPractitionerField::FamilyName, "Moreau"),
            (NewPractitionerField::Password, "collegue123"),
            (NewPractitionerField::Confirm, "collegue123"),
        ] {
            let _ = app.update(Message::Settings(SettingsMessage::NewPractitionerChanged(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Settings(SettingsMessage::AddPractitioner));
        let colleague = app
            .practitioners
            .iter()
            .find(|p| p.family_name == "Moreau")
            .and_then(|p| p.id)
            .unwrap();
        let _ = app.update(Message::Lock);
        login(app, colleague, "collegue123");
        let cabinet = app.session.as_ref().unwrap().cabinet.clone().unwrap();
        let _ = app.update(Message::Navigate(Page::Settings));
        let _ = app.update(Message::Settings(SettingsMessage::EditCabinet(
            cabinet.id.unwrap(),
        )));
        let _ = app.update(Message::Settings(SettingsMessage::CabinetChanged(
            CabinetField::Siret,
            "98765432100011".into(),
        )));
        let _ = app.update(Message::Settings(SettingsMessage::SaveCabinet));
        configure(app);
        colleague
    }

    /// Ouvre le dossier du patient et son onglet « Factures ».
    fn open_invoices_tab(app: &mut Osteo, patient: i64) {
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Invoices));
    }

    /// Un patient avec deux factures du praticien connecté.
    fn patient_with_two_invoices() -> (Osteo, i64) {
        let mut app = app();
        configure(&mut app);
        let a = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(a));
        bill_new_consultation(&mut app);
        bill_new_consultation(&mut app);
        open_invoices_tab(&mut app, a);
        (app, a)
    }

    fn ids(invoices: &[&Invoice]) -> Vec<i64> {
        invoices.iter().map(|i| i.id.unwrap()).collect()
    }

    #[test]
    fn factures_du_patient_seulement_les_siennes() {
        let mut app = app();
        configure(&mut app);
        let me = app.practitioner_id().unwrap();
        let (a, b) = (app.patients[0].id.unwrap(), app.patients[1].id.unwrap());
        let _ = app.update(Message::PatientSelected(a));
        bill_new_consultation(&mut app);
        bill_new_consultation(&mut app);
        let _ = app.update(Message::PatientSelected(b));
        bill_new_consultation(&mut app);

        // Une collègue facture aussi le patient A (les patients sont partagés).
        login_colleague(&mut app);
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::PatientSelected(a));
        bill_new_consultation(&mut app);
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);

        open_invoices_tab(&mut app, a);
        let shown = app.patient_invoices();
        assert_eq!(shown.len(), 2, "ni celle de B, ni celle de la collègue");
        assert!(
            shown
                .iter()
                .all(|i| i.patient_id == a && i.practitioner_id == me)
        );
        assert!(shown[0].date >= shown[1].date, "la plus récente d'abord");
        assert!(
            shown[0].sequence > shown[1].sequence,
            "même ordre que la page Factures"
        );

        // Aucun patient sélectionné : rien.
        app.selected = None;
        assert!(app.patient_invoices().is_empty());
    }

    #[test]
    fn pdf_depuis_l_onglet_patient() {
        let (app, _) = patient_with_two_invoices();
        // Le bouton « PDF » envoie `OpenInvoicePdf`, qui exporte puis lance une
        // visionneuse : on vérifie ici l'export, sans rien ouvrir.
        let invoice = app.patient_invoices()[0].clone();
        let visuals = app.visuals(&invoice.snapshot.issuer);
        let path = pdf::export(&invoice, None, &visuals, &app.dirs.invoices).unwrap();
        assert!(path.starts_with(&app.dirs.invoices));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            pdf::render(&invoice, None, &visuals).unwrap()
        );
    }

    #[test]
    fn envoi_depuis_l_onglet_patient() {
        let (mut app, a) = patient_with_two_invoices();
        connect_mail(&mut app);
        open_invoices_tab(&mut app, a);
        let id = app.patient_invoices()[0].id.unwrap();
        let _ = app.update(Message::OpenSendInvoice(id));
        let form = app.send_form.as_ref().expect("fenêtre ouverte");
        let email = app
            .patients
            .iter()
            .find(|p| p.id == Some(a))
            .unwrap()
            .email
            .clone();
        assert_eq!(form.to, email, "pré-rempli avec l'adresse du patient");
        let _ = app.update(Message::SendForm(SendMessage::To("lea@example.fr".into())));
        let _ = app.update(Message::SendForm(SendMessage::Send));

        assert_eq!(
            app.fake_mailer.sent().last().unwrap().1.to,
            "lea@example.fr"
        );
        assert!(app.send_form.is_none());
        // Même état d'envoi pour les deux vues : une seule table.
        assert!(matches!(
            app.email_statuses.get(&id),
            Some(EmailStatus::Sent(_))
        ));
        assert_eq!(app.tab, Tab::Invoices, "on reste dans le dossier");
    }

    #[test]
    fn echec_d_envoi_depuis_l_onglet_patient() {
        let (mut app, a) = patient_with_two_invoices();
        connect_mail(&mut app);
        open_invoices_tab(&mut app, a);
        let id = app.patient_invoices()[0].id.unwrap();
        app.fake_mailer.fail_with(Some(MailError::Auth));
        let _ = app.update(Message::OpenSendInvoice(id));
        let _ = app.update(Message::SendForm(SendMessage::To("lea@example.fr".into())));
        let _ = app.update(Message::SendForm(SendMessage::Send));
        assert!(matches!(
            app.email_statuses.get(&id),
            Some(EmailStatus::Failed(_))
        ));
        // Le bouton reste cliquable : on peut réessayer.
        let _ = app.update(Message::Escape);
        app.fake_mailer.fail_with(None);
        let _ = app.update(Message::OpenSendInvoice(id));
        assert!(app.send_form.is_some());
    }

    #[test]
    fn annuler_depuis_l_onglet_patient() {
        let (mut app, _) = patient_with_two_invoices();
        let original = app.patient_invoices()[0].clone();
        let id = original.id.unwrap();

        let _ = app.update(Message::AskCancelInvoice(id));
        assert_eq!(app.confirm_cancel, Some(id));
        assert_eq!(app.patient_invoices().len(), 2, "rien d'émis avant « Oui »");

        let _ = app.update(Message::ConfirmCancelInvoice(id));
        let shown = app.patient_invoices();
        assert_eq!(shown.len(), 3);
        let credit = shown[0];
        assert!(credit.is_credit_note());
        assert_eq!(credit.amount.cents(), -original.amount.cents());
        assert_eq!(credit.cancels, Some(id));
        assert_eq!(
            credit.sequence,
            original.sequence + 1,
            "numérotation continue"
        );
        assert!(
            shown
                .iter()
                .find(|i| i.id == Some(id))
                .unwrap()
                .is_cancelled()
        );
        // Visible aussi sur la page « Factures ».
        assert!(app.invoices.iter().any(|i| i.id == credit.id));
        assert_eq!(app.confirm_cancel, None);
    }

    #[test]
    fn quitter_abandonne_l_annulation() {
        let leave: [fn(&mut Osteo, i64); 3] = [
            |app, _| {
                let _ = app.update(Message::TabSelected(Tab::Consultations));
            },
            |app, other| {
                let _ = app.update(Message::PatientSelected(other));
            },
            |app, _| {
                let _ = app.update(Message::Lock);
            },
        ];
        for leave in leave {
            let (mut app, _) = patient_with_two_invoices();
            let other = app.patients[1].id.unwrap();
            let id = app.patient_invoices()[0].id.unwrap();
            let before = app.db.invoices().unwrap().len();
            let _ = app.update(Message::AskCancelInvoice(id));
            leave(&mut app, other);
            assert_eq!(app.confirm_cancel, None);
            assert_eq!(app.db.invoices().unwrap().len(), before, "aucun avoir");
        }
    }

    #[test]
    fn marquer_payee_depuis_l_onglet_patient() {
        let (mut app, _) = patient_with_two_invoices();
        let unpaid = app
            .patient_invoices()
            .into_iter()
            .find(|i| invoicing::is_unpaid(i))
            .map(|i| i.id.unwrap());
        // Une facture émise réglée d'office : on la remet en impayée.
        let id = unpaid.unwrap_or_else(|| {
            let i = app.patient_invoices()[0].clone();
            app.db
                .set_payment(i.id.unwrap(), i.payment_method, None)
                .unwrap();
            app.reload_invoices();
            i.id.unwrap()
        });
        let _ = app.update(Message::AskInvoicePayment(id));
        let _ = app.update(Message::MarkInvoicePaid(id, PaymentMethod::Cash));
        let paid = app
            .patient_invoices()
            .into_iter()
            .find(|i| i.id == Some(id))
            .unwrap();
        assert!(paid.paid_on.is_some());
    }

    /// 45 factures sur le mois en cours, page « Factures » ouverte.
    fn app_with_45_invoices() -> Osteo {
        let mut app = app();
        configure(&mut app);
        let a = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(a));
        for _ in 0..45 {
            bill_new_consultation(&mut app);
        }
        let _ = app.update(Message::Navigate(Page::Invoices));
        assert_eq!(app.invoice_selection.apply(&app.invoices).len(), 45);
        app
    }

    #[test]
    fn pagination_decoupe_la_page_factures() {
        let mut app = app_with_45_invoices();
        let page = |app: &Osteo| {
            let shown = app.invoice_selection.apply(&app.invoices);
            ids(app.invoice_pager.slice(&shown))
        };
        let all = ids(&app.invoice_selection.apply(&app.invoices));
        assert_eq!(page(&app), all[..20]);
        let _ = app.update(Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(1)));
        assert_eq!(page(&app), all[20..40]);
        let _ = app.update(Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(2)));
        assert_eq!(page(&app), all[40..]);
        let _ = app.update(Message::Pager(
            PagerTarget::Invoices,
            PagerMessage::Size(PageSize::P50),
        ));
        assert_eq!(page(&app), all);

        // L'onglet patient a sa propre pagination, sans effet sur l'autre.
        let a = app.patients[0].id.unwrap();
        open_invoices_tab(&mut app, a);
        assert_eq!(app.patient_invoice_pager.size, PageSize::P20);
        assert_eq!(
            app.patient_invoice_pager
                .slice(&app.patient_invoices())
                .len(),
            20
        );
        assert_eq!(app.invoice_pager.size, PageSize::P50);
    }

    #[test]
    fn pagination_revient_a_la_page_1() {
        let mut app = app_with_45_invoices();
        let goto = Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(2));
        for message in [
            Message::InvoiceFilter(Filter::Unpaid),
            Message::InvoiceFilter(Filter::All),
            Message::CashedOnly(true),
            Message::InvoicePeriodShift(-1),
            Message::InvoicePeriodToday,
            Message::InvoicePeriodKind(PeriodKind::Year),
            Message::Pager(PagerTarget::Invoices, PagerMessage::Size(PageSize::P100)),
        ] {
            let _ = app.update(goto.clone());
            assert_eq!(app.invoice_pager.page, 2);
            let _ = app.update(message.clone());
            assert_eq!(app.invoice_pager.page, 0, "après {message:?}");
        }

        // Autre patient : page 1, mais la taille choisie est gardée.
        let (a, b) = (app.patients[0].id.unwrap(), app.patients[1].id.unwrap());
        open_invoices_tab(&mut app, a);
        let target = PagerTarget::PatientInvoices;
        let _ = app.update(Message::Pager(target, PagerMessage::Size(PageSize::P50)));
        let _ = app.update(Message::Pager(target, PagerMessage::Goto(1)));
        let _ = app.update(Message::PatientSelected(b));
        assert_eq!(app.patient_invoice_pager.page, 0);
        assert_eq!(app.patient_invoice_pager.size, PageSize::P50);

        // Verrouiller : page 1 partout, tailles gardées.
        let _ = app.update(Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(1)));
        let _ = app.update(Message::Lock);
        assert_eq!(app.invoice_pager.page, 0);
        assert_eq!(app.invoice_pager.size, PageSize::P100);
    }

    #[test]
    fn pagination_ne_change_pas_le_total_ni_le_csv() {
        let mut app = app_with_45_invoices();
        let dir = app.dirs.backups.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let measure = |app: &mut Osteo, name: &str| {
            let total = invoicing::total(&app.invoice_selection.apply(&app.invoices));
            let _ = app.update(Message::CsvSaveTo(Some(dir.join(name)), false));
            (total, std::fs::read_to_string(dir.join(name)).unwrap())
        };
        let first = measure(&mut app, "page1.csv");
        let _ = app.update(Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(2)));
        let last = measure(&mut app, "page3.csv");
        assert_eq!(first, last);
        // 45 lignes, un en-tête et la ligne « Total ».
        assert_eq!(first.1.lines().count(), 47);
    }

    #[test]
    fn annuler_en_derniere_page_reste_sur_une_page_valide() {
        let mut app = app_with_45_invoices();
        let shown = app.invoice_selection.apply(&app.invoices).len();
        let _ = app.update(Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(9)));
        // Page trop loin : bornée à la dernière à l'affichage.
        assert_eq!(app.invoice_pager.current(shown), 2);
        let _ = app.update(Message::InvoiceFilter(Filter::Unpaid));
        let _ = app.update(Message::Pager(PagerTarget::Invoices, PagerMessage::Goto(9)));
        let n = app.invoice_selection.apply(&app.invoices).len();
        assert!(app.invoice_pager.current(n) < app.invoice_pager.pages(n));
    }

    // ─────────────────────── Tableau de bord : comparaisons ───────────────────────

    use crate::stats::Comparison;

    /// Deux séances ce mois-ci, dont une facturée ; tableau de bord ouvert.
    fn dashboard_with_activity() -> Osteo {
        let mut app = app();
        configure(&mut app);
        let a = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(a));
        bill_new_consultation(&mut app);
        bill_new_consultation(&mut app);
        let _ = app.update(Message::Navigate(Page::Dashboard));
        app
    }

    #[test]
    fn tableau_de_bord_comparaison() {
        let mut app = dashboard_with_activity();
        let today = Local::now().date_naive();
        let dash = |message| Message::Dashboard(message);
        assert_eq!(app.dashboard.period, stats::Period::Month);
        assert_eq!(app.dashboard.comparison, Comparison::LastYear);
        // Rien l'an dernier : comparaison à zéro, pas absente.
        assert_eq!(app.dashboard.stats.compared_consultations, Some(0));

        // Le mois dernier, comparé au mois en cours choisi dans la liste.
        let _ = app.update(dash(DashboardMessage::Previous));
        let _ = app.update(dash(DashboardMessage::Compare(Comparison::Custom(today))));
        assert!(app.dashboard.comparison.is_custom());
        let current = app
            .dashboard
            .choices
            .iter()
            .find(|c| {
                stats::Period::Month
                    .range(c.anchor)
                    .is_some_and(|(s, e)| s <= today && today < e)
            })
            .cloned()
            .expect("le mois en cours est proposé");
        let _ = app.update(dash(DashboardMessage::CompareTo(current.clone())));
        assert_eq!(app.dashboard.comparison, Comparison::Custom(current.anchor));
        assert_eq!(app.dashboard.stats.compared_consultations, Some(2));
        assert_eq!(
            app.dashboard.stats.compared_revenue,
            Some(app.invoices.iter().map(|i| i.amount).sum())
        );

        // Période précédente : le mois d'avant le mois affiché.
        let _ = app.update(dash(DashboardMessage::Compare(Comparison::Previous)));
        assert_eq!(app.dashboard.comparison, Comparison::Previous);
        assert_eq!(app.dashboard.stats.compared_consultations, Some(0));

        // « Mois dernier » n'existe pas en vue Année : on passe à « l'an dernier ».
        let _ = app.update(dash(DashboardMessage::Period(stats::Period::Year)));
        assert_eq!(app.dashboard.comparison, Comparison::LastYear);
        let _ = app.update(dash(DashboardMessage::Period(stats::Period::Month)));

        // Changer de vue : retour à la période en cours, « au choix » oublié.
        let _ = app.update(dash(DashboardMessage::Compare(Comparison::Custom(today))));
        let _ = app.update(dash(DashboardMessage::Period(stats::Period::Year)));
        assert_eq!(app.dashboard.anchor, today);
        assert_eq!(app.dashboard.comparison, Comparison::LastYear);
        // Vue Jour : aucune comparaison.
        let _ = app.update(dash(DashboardMessage::Period(stats::Period::Day)));
        let s = &app.dashboard.stats;
        assert_eq!(
            (
                s.compared_consultations,
                s.compared_revenue,
                s.compared_cashed
            ),
            (None, None, None)
        );
        assert!(app.dashboard.choices.is_empty());
    }

    #[test]
    fn tableau_de_bord_navigation() {
        let mut app = dashboard_with_activity();
        let today = Local::now().date_naive();
        let dash = |message| Message::Dashboard(message);
        let month = stats::Period::Month;

        // « ‹ » en vue Mois : le mois d'avant, comparé au même mois de l'an dernier.
        let _ = app.update(dash(DashboardMessage::Previous));
        let shown = month.range(app.dashboard.anchor).unwrap();
        assert_eq!(shown, month.range(month.shift(today, -1)).unwrap());
        assert_eq!(app.dashboard.stats.consultations, 0);
        let compared =
            stats::compare_anchor(month, app.dashboard.anchor, app.dashboard.comparison).unwrap();
        assert_eq!(
            month.range(compared).unwrap().0,
            shown.0.checked_sub_months(chrono::Months::new(12)).unwrap(),
            "la comparaison suit la période affichée"
        );

        // Depuis un jour passé, passer en vue Mois affiche le mois en cours.
        let _ = app.update(dash(DashboardMessage::Period(stats::Period::Day)));
        let _ = app.update(dash(DashboardMessage::Previous));
        let _ = app.update(dash(DashboardMessage::Previous));
        assert_ne!(app.dashboard.anchor, today);
        let _ = app.update(dash(DashboardMessage::Period(month)));
        assert_eq!(app.dashboard.anchor, today);
        assert_eq!(app.dashboard.stats.consultations, 2);
    }

    // ─────────────── Administration (specs/012-admin-role) ───────────────

    mod admin {
        use super::*;
        use crate::ui::admin::AdminMessage as A;

        const RESERVED: &str = "Réservé à l'administrateur.";

        fn admin_msg(m: A) -> Message {
            Message::Settings(SettingsMessage::Admin(m))
        }

        fn files(dir: &std::path::Path) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        }

        fn retire(app: &mut Osteo, id: i64) {
            let _ = app.update(admin_msg(A::AskRetire(id)));
            assert!(app.admin_form.is_some(), "{:?}", app.error());
            let _ = app.update(Message::Admin(A::Confirm));
        }

        /// Camille (administratrice) et Inès (collègue, une facture impayée).
        /// Renvoie l'application connectée en Camille, et les deux identifiants.
        fn colleague_with_invoice() -> (Osteo, i64, i64) {
            let mut app = app();
            configure(&mut app);
            let me = app.practitioner_id().unwrap();
            let colleague = login_colleague(&mut app);
            bill_new_consultation(&mut app);
            assert_eq!(app.invoices.len(), 1);
            let patient = app.selected.unwrap();
            let _ = app.update(Message::Lock);
            login(&mut app, me, PASSWORD);
            // Aucun dossier n'est ouvert après la connexion : on rouvre celui-ci.
            let _ = app.update(Message::PatientSelected(patient));
            (app, me, colleague)
        }

        #[test]
        fn le_premier_praticien_est_administrateur() {
            let mut app = app();
            assert!(app.is_admin());
            let plain = add_practitioner(&mut app, "Inès", "Moreau", false);
            let admin = add_practitioner(&mut app, "Paul", "Leroy", true);
            let flag = |app: &Osteo, id| {
                app.practitioners
                    .iter()
                    .find(|p| p.id == Some(id))
                    .unwrap()
                    .is_admin
            };
            assert!(!flag(&app, plain));
            assert!(flag(&app, admin));
        }

        #[test]
        fn un_non_administrateur_ne_peut_rien_changer() {
            let mut app = app();
            let me = app.practitioner_id().unwrap();
            let _ = login_colleague(&mut app);
            assert!(!app.is_admin());
            let _ = app.update(Message::Navigate(Page::Settings));
            let elsewhere = std::env::temp_dir().join("osteo-ne-doit-pas-exister");
            let before = (
                app.db.practitioners().unwrap(),
                app.db.cabinets().unwrap(),
                app.settings.clone(),
                files(&app.dirs.backups),
            );
            for message in [
                Message::Settings(SettingsMessage::NewCabinet),
                Message::Settings(SettingsMessage::CabinetChanged(
                    CabinetField::Name,
                    "Pirate".into(),
                )),
                Message::Settings(SettingsMessage::AddPractitioner),
                Message::Settings(SettingsMessage::BackupNow),
                Message::Settings(SettingsMessage::SaveBackupSettings),
                Message::Settings(SettingsMessage::StartImport),
                Message::ExportTo(Some(elsewhere.join("export.osteo"))),
                Message::RestoreChosen(Some(elsewhere.join("x.osteo"))),
                Message::BackupDirChosen(Some(elsewhere.clone())),
                Message::ImportFolderChosen(Some(elsewhere.clone())),
                admin_msg(A::AskRetire(me)),
                admin_msg(A::ToggleAdmin(me, false)),
                Message::Admin(A::Confirm),
                Message::InvoiceOwner(Some(me)),
            ] {
                app.toasts.clear();
                let label = format!("{message:?}");
                let _ = app.update(message);
                assert_eq!(app.error(), Some(RESERVED), "{label}");
            }
            assert!(app.settings_form.as_ref().unwrap().cabinet.is_none());
            assert!(app.import.is_none() && app.restore_candidate.is_none());
            assert!(!elsewhere.exists());
            let after = (
                app.db.practitioners().unwrap(),
                app.db.cabinets().unwrap(),
                app.settings.clone(),
                files(&app.dirs.backups),
            );
            assert_eq!(before.0, after.0);
            assert_eq!(before.1, after.1);
            assert_eq!(before.2, after.2);
            assert_eq!(before.3, after.3, "aucune sauvegarde écrite");
        }

        #[test]
        fn un_non_administrateur_enregistre_seulement_son_siret() {
            let mut app = app();
            let colleague = login_colleague(&mut app);
            let cabinet = app.session.as_ref().unwrap().cabinet.clone().unwrap();
            let id = cabinet.id.unwrap();
            let _ = app.update(Message::Settings(SettingsMessage::EditCabinet(id)));
            let _ = app.update(Message::Settings(SettingsMessage::CabinetChanged(
                CabinetField::Siret,
                "11122233300044".into(),
            )));
            let _ = app.update(Message::Settings(SettingsMessage::SaveCabinet));
            assert_eq!(app.error(), None);
            assert_eq!(
                app.db.memberships_of(colleague).unwrap()[0].siret,
                "11122233300044"
            );
            let stored = app.db.cabinets().unwrap();
            assert_eq!(stored[0].name, cabinet.name, "le cabinet ne change pas");

            // Son profil reste à lui.
            let _ = app.update(Message::Navigate(Page::Profile));
            let _ = app.update(Message::Profile(ProfileMessage::Changed(
                ProfileField::ProfessionalId,
                "999".into(),
            )));
            let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Identity)));
            assert_eq!(
                app.db
                    .practitioner(colleague)
                    .unwrap()
                    .profile
                    .professional_id,
                "999"
            );

            // La sauvegarde automatique de fermeture n'est pas une action réservée.
            let _ = app.update(Message::CloseRequested);
            assert!(
                files(&app.dirs.backups)
                    .iter()
                    .any(|f| f.starts_with("auto-")),
                "{:?}",
                files(&app.dirs.backups)
            );
        }

        /// Retirer un praticien oublie son secret de connexion sans saisie,
        /// et un secret restant ne connecte pas un praticien retiré.
        #[test]
        fn retrait_oublie_la_connexion_sans_saisie() {
            let (mut app, me, colleague) = colleague_with_invoice();
            let key = app.login_key(colleague);
            app.login_secrets.set(&key, "secret-de-test").unwrap();
            retire(&mut app, colleague);
            assert_eq!(app.login_secrets.get(&key), Ok(None));

            // Un secret laissé là (autre poste…) ne sert à rien.
            app.login_secrets.set(&key, "secret-de-test").unwrap();
            let _ = app.update(Message::Lock);
            if let Screen::Login(form) = &mut app.screen {
                form.selected = Some(colleague);
            }
            let read = app.login_secrets.get(&key);
            let _ = app.update(Message::AutoUnlockRead(colleague, read));
            assert!(matches!(app.screen, Screen::Login(_)));
            assert_ne!(app.practitioner_id(), Some(colleague));
            let _ = me;
        }

        #[test]
        fn retirer_un_praticien() {
            let (mut app, me, colleague) = colleague_with_invoice();
            let invoices = app.db.invoices().unwrap();
            let consultations = app.db.consultations_of(app.selected.unwrap()).unwrap();

            // Pas soi-même.
            let _ = app.update(admin_msg(A::AskRetire(me)));
            assert!(app.admin_form.is_none());
            assert_eq!(
                app.error(),
                Some("Vous ne pouvez pas vous retirer vous-même.")
            );

            // Annuler ne change rien (Échap non plus).
            let _ = app.update(admin_msg(A::AskRetire(colleague)));
            match &app.admin_form {
                Some(AdminForm::Retire { summary, .. }) => {
                    assert_eq!((summary.consultations, summary.invoices), (1, 1))
                }
                _ => panic!("confirmation attendue"),
            }
            let _ = app.update(Message::Escape);
            assert!(app.admin_form.is_none());
            assert!(app.db.practitioner(colleague).unwrap().is_active());

            retire(&mut app, colleague);
            assert!(
                app.admin_form.is_none(),
                "{:?}",
                app.admin_form.as_ref().map(|_| ())
            );
            assert!(!app.db.practitioner(colleague).unwrap().is_active());
            assert!(
                files(&app.dirs.backups)
                    .iter()
                    .any(|f| f.starts_with("avant-administration-")),
                "copie de sécurité"
            );
            assert_eq!(app.db.invoices().unwrap(), invoices, "factures intactes");
            assert_eq!(
                app.db
                    .consultations_of(app.selected.unwrap())
                    .unwrap()
                    .len(),
                consultations.len()
            );

            // Il ne peut plus se connecter.
            let _ = app.update(Message::Lock);
            login(&mut app, colleague, "collegue123");
            assert!(!matches!(app.screen, Screen::Main));

            // Réintégré : il se reconnecte avec son mot de passe, SIRET retrouvé.
            login(&mut app, me, PASSWORD);
            let _ = app.update(admin_msg(A::Reinstate(colleague)));
            let _ = app.update(Message::Lock);
            login(&mut app, colleague, "collegue123");
            assert!(matches!(app.screen, Screen::Main));
            assert_eq!(
                app.db.memberships_of(colleague).unwrap()[0].siret,
                "98765432100011"
            );
        }

        #[test]
        fn le_dernier_connecte_retire_n_est_plus_preselectionne() {
            let (mut app, me, colleague) = colleague_with_invoice();
            let _ = app.update(Message::Lock);
            login(&mut app, colleague, "collegue123");
            let _ = app.update(Message::Lock);
            login(&mut app, me, PASSWORD);
            retire(&mut app, colleague);
            app.settings.last_practitioner = Some(colleague);
            let _ = app.update(Message::Lock);
            match &app.screen {
                Screen::Login(form) => assert_eq!(form.selected, Some(me), "seul actif"),
                _ => panic!("écran de connexion attendu"),
            }
        }

        #[test]
        fn retrait_annule_si_la_copie_echoue() {
            let (mut app, _, colleague) = colleague_with_invoice();
            let _ = std::fs::remove_dir_all(&app.dirs.backups);
            std::fs::write(&app.dirs.backups, "un fichier, pas un dossier").unwrap();
            retire(&mut app, colleague);
            let error = match &app.admin_form {
                Some(AdminForm::Retire { error, .. }) => error.clone().unwrap(),
                _ => panic!("la fenêtre reste ouverte"),
            };
            assert!(error.starts_with("Rien n'a été modifié"), "{error}");
            assert!(app.db.practitioner(colleague).unwrap().is_active());
            std::fs::remove_file(&app.dirs.backups).unwrap();
        }

        #[test]
        fn toujours_un_administrateur() {
            let mut app = app();
            let me = app.practitioner_id().unwrap();
            let _ = app.update(admin_msg(A::ToggleAdmin(me, false)));
            assert_eq!(app.error(), Some("Il faut au moins un administrateur."));
            assert!(app.is_admin());

            let other = add_practitioner(&mut app, "Paul", "Leroy", false);
            let _ = app.update(admin_msg(A::ToggleAdmin(other, true)));
            let _ = app.update(admin_msg(A::ToggleAdmin(me, false)));
            assert!(!app.is_admin(), "effet immédiat");
            app.toasts.clear();
            let _ = app.update(Message::Settings(SettingsMessage::NewCabinet));
            assert_eq!(app.error(), Some(RESERVED));
        }

        /// Ajoute un second cabinet ; renvoie son identifiant.
        fn second_cabinet(app: &mut Osteo) -> i64 {
            let _ = app.update(Message::Navigate(Page::Settings));
            let _ = app.update(Message::Settings(SettingsMessage::NewCabinet));
            for (field, value) in [
                (CabinetField::Name, "Be Good Fitness"),
                (CabinetField::Street, "5 rue du Sport"),
                (CabinetField::City, "Villeurbanne"),
                (CabinetField::Siret, "12345678900020"),
            ] {
                let _ = app.update(Message::Settings(SettingsMessage::CabinetChanged(
                    field,
                    value.into(),
                )));
            }
            let _ = app.update(Message::Settings(SettingsMessage::SaveCabinet));
            app.cabinets.last().and_then(|c| c.id).unwrap()
        }

        fn delete_cabinet(app: &mut Osteo, id: i64) {
            let _ = app.update(admin_msg(A::AskDeleteCabinet(id)));
            let _ = app.update(Message::Admin(A::Confirm));
        }

        #[test]
        fn supprimer_un_cabinet_jamais_utilise() {
            let mut app = app();
            let first = app
                .session
                .as_ref()
                .unwrap()
                .cabinet
                .as_ref()
                .unwrap()
                .id
                .unwrap();
            let second = second_cabinet(&mut app);
            delete_cabinet(&mut app, second);
            assert!(app.cabinets.iter().all(|c| c.id != Some(second)), "effacé");

            // Ni le cabinet actuel, ni le dernier.
            let _ = app.update(admin_msg(A::AskDeleteCabinet(first)));
            assert!(app.admin_form.is_none());
            assert_eq!(
                app.error(),
                Some("Changez d'abord de cabinet : vous travaillez dans celui-ci.")
            );
        }

        #[test]
        fn supprimer_un_cabinet_qui_a_servi() {
            let mut app = app();
            configure(&mut app);
            let first = app
                .session
                .as_ref()
                .unwrap()
                .cabinet
                .as_ref()
                .unwrap()
                .id
                .unwrap();
            let second = second_cabinet(&mut app);
            let _ = app.update(Message::SwitchCabinet(second));
            let _ = app.update(Message::Navigate(Page::Patients));
            bill_new_consultation(&mut app);
            let invoice = app.invoices[0].clone();
            let pdf_before = pdf::render(&invoice, None, &app.visuals(&invoice.snapshot.issuer));

            // Une consultation laissée en cours dans ce cabinet.
            let _ = app.update(Message::NewConsultation);
            let _ = app.update(Message::Editor(EditorMessage::ReasonChanged(
                "Cervicalgie".into(),
            )));
            let _ = app.update(Message::SwitchCabinet(first));
            let _ = app.update(Message::Navigate(Page::Settings));
            delete_cabinet(&mut app, second);

            let archived = app.cabinets.iter().find(|c| c.id == Some(second)).unwrap();
            assert!(!archived.is_active(), "gardé, marqué supprimé");
            assert!(
                app.user_block()
                    .cabinets
                    .iter()
                    .all(|(id, _, _)| *id != second)
            );
            assert_eq!(
                app.default_cabinet_for(app.practitioner_id().unwrap()),
                Some(first)
            );
            assert_eq!(app.db.invoice(invoice.id.unwrap()).unwrap(), invoice);
            let pdf_after = pdf::render(&invoice, None, &app.visuals(&invoice.snapshot.issuer));
            assert_eq!(pdf_before.ok(), pdf_after.ok(), "PDF identique");
            let _ = app.update(Message::SwitchCabinet(second));
            assert_eq!(
                app.session.as_ref().unwrap().cabinet.as_ref().unwrap().id,
                Some(first),
                "on n'entre plus dans un cabinet supprimé"
            );

            // La consultation en cours se facture encore, au nom de ce cabinet.
            let _ = app.update(Message::Navigate(Page::Patients));
            let in_progress = stored(&app)
                .into_iter()
                .find(|c| c.status == Status::InProgress)
                .and_then(|c| c.id)
                .unwrap();
            let _ = app.update(Message::ConsultationSelected(in_progress));
            let _ = app.update(Message::Editor(EditorMessage::Close));
            let _ = app.update(Message::Billing(BillingMessage::Confirm));
            let billed = app
                .invoices
                .iter()
                .find(|i| i.consultation_id == Some(in_progress))
                .expect("facturée");
            assert_eq!(billed.cabinet_id, Some(second));

            // Rétablissement.
            let _ = app.update(admin_msg(A::RestoreCabinet(second)));
            assert!(
                app.user_block()
                    .cabinets
                    .iter()
                    .any(|(id, _, _)| *id == second)
            );
        }

        #[test]
        fn gerer_les_factures_d_un_praticien_retire() {
            let (mut app, me, colleague) = colleague_with_invoice();
            let patient = app.selected.unwrap();
            let mine = app.invoices.clone();
            retire(&mut app, colleague);
            assert_eq!(app.retired_owners.len(), 1);

            let _ = app.update(Message::InvoiceOwner(Some(colleague)));
            assert_eq!(app.error(), None);
            let id = app.page_invoices()[0].id.unwrap();
            assert_eq!(app.page_invoices()[0].practitioner_id, colleague);
            assert_eq!(app.invoices, mine, "ses propres factures ne bougent pas");

            // Impayée d'abord (la facturation du test l'a marquée payée).
            app.db.set_payment(id, PaymentMethod::Card, None).unwrap();
            let _ = app.update(Message::InvoiceOwner(Some(colleague)));
            assert!(app.invoice(id).unwrap().paid_on.is_none());
            let _ = app.update(Message::MarkInvoicePaid(id, PaymentMethod::Cash));
            let paid = app.invoice(id).unwrap();
            assert!(paid.paid_on.is_some());
            assert_eq!(paid.payment_method, PaymentMethod::Cash);

            let _ = app.update(Message::OpenSendInvoice(id));
            assert_eq!(app.error(), Some("Cette facture n'est pas la vôtre."));
            assert!(app.send_form.is_none());
            app.toasts.clear();

            let _ = app.update(Message::ConfirmCancelInvoice(id));
            let credit = app
                .page_invoices()
                .iter()
                .find(|i| i.is_credit_note())
                .cloned()
                .expect("avoir émis");
            assert_eq!(credit.practitioner_id, colleague);
            assert_eq!(credit.sequence, 2, "suite de sa numérotation");
            assert_eq!(credit.snapshot.issuer.practitioner_family_name, "MOREAU");
            assert_eq!(app.invoices, mine);
            assert!(
                app.db
                    .invoices()
                    .unwrap()
                    .iter()
                    .all(|i| i.practitioner_id != me)
            );

            // L'onglet du patient reste celui du praticien connecté.
            open_invoices_tab(&mut app, patient);
            assert!(app.patient_invoices().is_empty());

            // Un collègue actif n'est pas proposé.
            let other = add_practitioner(&mut app, "Paul", "Leroy", false);
            let _ = app.update(Message::InvoiceOwner(Some(other)));
            assert_eq!(app.error(), Some(RESERVED));
        }

        #[test]
        fn un_non_administrateur_ne_touche_pas_aux_factures_des_autres() {
            let (mut app, me, colleague) = colleague_with_invoice();
            // Camille facture aussi, puis on se connecte en Inès.
            bill_new_consultation(&mut app);
            let camille_invoice = app.invoices[0].id.unwrap();
            let before = app.db.invoice(camille_invoice).unwrap();
            let _ = app.update(Message::Lock);
            login(&mut app, colleague, "collegue123");
            assert!(!app.is_admin());
            for message in [
                Message::MarkInvoicePaid(camille_invoice, PaymentMethod::Cash),
                Message::ConfirmCancelInvoice(camille_invoice),
                Message::OpenInvoicePdf(camille_invoice),
            ] {
                app.toasts.clear();
                let _ = app.update(message);
                assert!(app.error().is_some());
            }
            assert_eq!(app.db.invoice(camille_invoice).unwrap(), before);
            assert_eq!(
                app.db
                    .invoices()
                    .unwrap()
                    .iter()
                    .filter(|i| i.is_credit_note())
                    .count(),
                0
            );
            let _ = app.update(Message::InvoiceOwner(Some(me)));
            assert_eq!(app.error(), Some(RESERVED));
        }
    }

    // ─────────────── Notifications (specs/013-toast-notifications) ───────────────

    mod notifications {
        use super::*;
        use crate::ui::admin::AdminMessage as A;

        /// Ajoute un cabinet depuis les paramètres (information « Cabinet
        /// enregistré. ») ; renvoie son identifiant.
        fn add_cabinet(app: &mut Osteo) -> i64 {
            let _ = app.update(Message::Navigate(Page::Settings));
            let _ = app.update(Message::Settings(SettingsMessage::NewCabinet));
            for (field, value) in [
                (CabinetField::Name, "Second cabinet"),
                (CabinetField::City, "Lyon"),
                (CabinetField::Siret, "12345678900020"),
            ] {
                let _ = app.update(Message::Settings(SettingsMessage::CabinetChanged(
                    field,
                    value.into(),
                )));
            }
            let _ = app.update(Message::Settings(SettingsMessage::SaveCabinet));
            app.cabinets
                .last()
                .and_then(|c| c.id)
                .expect("cabinet ajouté")
        }

        /// Une action refusée : retirer son propre statut d'unique
        /// administrateur.
        fn fail(app: &mut Osteo) {
            let me = app.practitioner_id().unwrap();
            let _ = app.update(Message::Settings(SettingsMessage::Admin(A::ToggleAdmin(
                me, false,
            ))));
        }

        fn later(seconds: u64) -> Message {
            Message::ToastTick(Instant::now() + Duration::from_secs(seconds))
        }

        #[test]
        fn notification_information_disparait_seule() {
            let mut app = app();
            add_cabinet(&mut app);
            assert_eq!(app.notice(), Some("Cabinet enregistré."));
            assert!(app.toasts.has_expiring(), "la minuterie tourne");
            let _ = app.update(later(4));
            assert_eq!(app.notice(), Some("Cabinet enregistré."));
            let _ = app.update(later(6));
            assert_eq!(app.notice(), None);
            assert!(!app.toasts.has_expiring(), "plus de minuterie");
        }

        #[test]
        fn notification_fermee_par_sa_croix() {
            let mut app = app();
            add_cabinet(&mut app);
            let id = app.toasts.items()[0].id;
            let _ = app.update(Message::DismissToast(id));
            assert!(app.toasts.is_empty());
        }

        #[test]
        fn notification_erreur_reste_affichee() {
            let mut app = app();
            fail(&mut app);
            let refused = Some("Il faut au moins un administrateur.");
            assert_eq!(app.error(), refused);
            assert!(
                !app.toasts.has_expiring(),
                "pas de minuterie pour une erreur"
            );
            let _ = app.update(later(3600));
            assert_eq!(app.error(), refused);
        }

        #[test]
        fn notification_les_messages_s_empilent() {
            let mut app = app();
            let second = add_cabinet(&mut app);
            let _ = app.update(Message::SwitchCabinet(second));
            fail(&mut app);
            let texts: Vec<&str> = app.toasts.items().iter().map(|t| t.text.as_str()).collect();
            assert_eq!(
                texts,
                [
                    "Cabinet enregistré.",
                    "Vous travaillez maintenant au cabinet « Second cabinet ».",
                    "Il faut au moins un administrateur.",
                ]
            );
            let _ = app.update(later(6));
            assert_eq!(app.toasts.items().len(), 1, "seule l'erreur reste");
        }

        #[test]
        fn notification_erreur_repetee_n_en_affiche_qu_une() {
            let mut app = app();
            fail(&mut app);
            fail(&mut app);
            assert_eq!(app.toasts.items().len(), 1);
        }

        #[test]
        fn verrouiller_efface_les_notifications() {
            let mut app = app();
            add_cabinet(&mut app);
            fail(&mut app);
            let _ = app.update(Message::Lock);
            assert!(app.toasts.is_empty());
        }
    }

    #[test]
    fn recherche_nom_prenom_dans_les_deux_ordres() {
        let mut app = Osteo::with_db(Db::open_in_memory().unwrap(), test_dirs());
        first_run(&mut app);
        let birth = NaiveDate::from_ymd_opt(1992, 3, 12).unwrap();
        for first in ["Léa", "Lucas"] {
            app.db
                .insert_patient(&Patient::new("Martin", first, birth))
                .unwrap();
        }
        app.reload_patients();

        let mut search = |query: &str| {
            let _ = app.update(Message::SearchChanged(query.into()));
            app.visible_patients()
                .iter()
                .map(|p| p.display_name())
                .collect::<Vec<_>>()
        };
        assert_eq!(search("martin lea"), ["MARTIN Léa"]);
        assert_eq!(search("lea martin"), ["MARTIN Léa"]);
        assert_eq!(search("Martin Léa"), ["MARTIN Léa"]);
        assert_eq!(search("martin").len(), 2);
        assert_eq!(search("").len(), 2, "champ vidé : tout le monde revient");
    }

    // ----- Disposition selon la taille de la fenêtre (spec 017) -----

    fn resize(app: &mut Osteo, width: f32) {
        let _ = app.update(Message::WindowResized(iced::Size::new(width, 800.0)));
    }

    #[test]
    fn disposition_redimensionner_ne_touche_que_la_taille() {
        let (mut app, patient) = patient_with_two_invoices();
        let invoice = app.patient_invoices()[0].id.unwrap();
        let _ = app.update(Message::AskCancelInvoice(invoice));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "Douleur lombaire");
        let _ = app.update(Message::SearchChanged("mar".into()));
        // `TabSelected` remet la confirmation à zéro : on la repose.
        let _ = app.update(Message::AskCancelInvoice(invoice));
        assert!(app.editor.as_ref().unwrap().dirty);

        for width in [960.0, 2560.0, 1280.0] {
            resize(&mut app, width);
            assert_eq!(app.window_size.width, width);
            assert_eq!(app.selected, Some(patient));
            assert_eq!(app.tab, Tab::Consultations);
            let editor = app.editor.as_ref().unwrap();
            assert!(editor.dirty, "rien n'a été enregistré ni perdu");
            assert_eq!(
                editor.consultation().text(TextField::Anamnesis).trim_end(),
                "Douleur lombaire"
            );
            assert_eq!(app.search, "mar");
            assert_eq!(app.confirm_cancel, Some(invoice));
        }
    }

    /// Fenêtre étroite, premier patient ouvert dans l'onglet « Consultations ».
    fn narrow_with_patient() -> (Osteo, i64) {
        let mut app = app();
        resize(&mut app, 960.0);
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        (app, patient)
    }

    /// Spec 003, US1 : sur l'écran habituel (1870 px), la consultation et la
    /// colonne Drapeaux sont côte à côte, à droite des séances.
    #[test]
    fn epuree_drapeaux_a_cote_de_la_consultation() {
        let mut app = app();
        resize(&mut app, 1870.0);
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        assert!(app.editor.is_some());
        let layout = app.layout();
        assert!(layout.side_panel, "drapeaux à droite des champs");
        assert_eq!(layout.sessions, ui::layout::SessionsMode::Column);
        // La recherche n'est pas à côté du dossier.
        assert!(!app.patient_list_requested);
    }

    /// Après la connexion, aucun dossier n'est ouvert : « Patients » montre
    /// la recherche, pas le premier patient venu.
    #[test]
    fn epuree_connexion_sans_dossier_ouvert() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        login(&mut app, me, PASSWORD);
        assert!(app.selected.is_none());
        let _ = app.update(Message::Navigate(Page::Patients));
        assert!(app.selected.is_none());
    }

    /// L'icône « Patients » mène toujours à la recherche, même avec un
    /// dossier ouvert, et enregistre la consultation en cours.
    #[test]
    fn epuree_icone_patients_mene_a_la_recherche() {
        let mut app = app();
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "Dorsalgie");
        let _ = app.update(Message::Navigate(Page::Invoices));
        let _ = app.update(Message::Navigate(Page::Patients));
        assert!(app.patient_list_requested, "depuis une autre page");
        let _ = app.update(Message::PatientSelected(patient));
        assert!(!app.patient_list_requested);
        let _ = app.update(Message::Navigate(Page::Patients));
        assert!(app.patient_list_requested, "depuis le dossier");
        assert!(
            stored(&app)
                .iter()
                .any(|c| c.text(TextField::Anamnesis).contains("Dorsalgie"))
        );
    }

    /// Le rouge compte parmi les 5 couleurs examinées, et a son « Rien de
    /// notable », enregistré avec la consultation.
    #[test]
    fn epuree_rouge_rien_de_notable() {
        let mut app = app();
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        let examined = |app: &Osteo| app.editor.as_ref().unwrap().colors_examined();
        assert_eq!(examined(&app), 0);
        let _ = app.update(Message::Editor(EditorMessage::RedNothing));
        assert_eq!(examined(&app), 1);
        let _ = app.update(Message::Editor(EditorMessage::PsyNothing(
            crate::model::flags::FlagColor::Jaune,
        )));
        assert_eq!(examined(&app), 2);
        let _ = app.update(Message::Autosave);
        assert_eq!(
            stored(&app)[0].flags.red_state(),
            crate::model::flags::ColorState::Nothing
        );
    }

    /// Spec 003, US3 : les trois chemins de retour à la recherche (bouton,
    /// icône, Ctrl K), chacun enregistrant la consultation en cours.
    #[test]
    fn epuree_trois_chemins_vers_la_recherche() {
        let mut app = app();
        let patient = app.patients[0].id.unwrap();
        for (i, way) in [
            Message::ShowPatientList,
            Message::Navigate(Page::Patients),
            Message::OpenPatientSearch,
        ]
        .into_iter()
        .enumerate()
        {
            let _ = app.update(Message::PatientSelected(patient));
            let _ = app.update(Message::TabSelected(Tab::Consultations));
            if app.editor.is_none() {
                let _ = app.update(Message::NewConsultation);
            }
            let note = format!("Note {i}");
            type_text(&mut app, TextField::Anamnesis, &note);
            let _ = app.update(way);
            assert!(app.patient_list_requested, "chemin {i}");
            assert!(
                stored(&app)
                    .iter()
                    .any(|c| c.text(TextField::Anamnesis).contains(&note)),
                "chemin {i} : consultation enregistrée"
            );
        }
        // Ctrl K depuis la page Factures.
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::Navigate(Page::Invoices));
        let _ = app.update(Message::OpenPatientSearch);
        assert_eq!(app.page, Page::Patients);
        assert!(app.patient_list_requested);
    }

    /// Ctrl K avant la connexion : rien.
    #[test]
    fn epuree_ctrl_k_ignore_avant_connexion() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        let _ = app.update(Message::OpenPatientSearch);
        assert!(!matches!(app.screen, Screen::Main));
        login(&mut app, me, PASSWORD);
        assert!(matches!(app.screen, Screen::Main));
    }

    /// Taper, choisir au clavier, ouvrir avec Entrée.
    #[test]
    fn epuree_recherche_au_clavier() {
        let mut app = app();
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::SearchChanged("e".into()));
        let visible: Vec<i64> = app.visible_patients().iter().filter_map(|p| p.id).collect();
        assert!(visible.len() >= 2, "{visible:?}");
        assert_eq!(app.highlighted, Some(0));
        let _ = app.update(Message::SearchMove(1));
        assert_eq!(app.highlighted, Some(1));
        // Pas plus haut que la première ligne, ni plus bas que la dernière.
        let _ = app.update(Message::SearchMove(-5));
        assert_eq!(app.highlighted, Some(0));
        for _ in 0..50 {
            let _ = app.update(Message::SearchMove(1));
        }
        assert_eq!(app.highlighted, Some(visible.len() - 1));
        let _ = app.update(Message::SearchMove(-(visible.len() as i32 - 2)));
        let _ = app.update(Message::SearchSubmit);
        assert_eq!(app.selected, Some(visible[1]));
        assert!(!app.patient_list_requested);

        // Aucun résultat : Entrée ne fait rien.
        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::SearchChanged("zzzz".into()));
        let _ = app.update(Message::SearchSubmit);
        assert!(app.patient_list_requested, "toujours sur la recherche");

        // Par la date de naissance.
        let target = app.patients[2].clone();
        let born = target.birth_date.format("%d/%m/%Y").to_string();
        let _ = app.update(Message::SearchChanged(born));
        assert!(app.visible_patients().iter().any(|p| p.id == target.id));
    }

    /// Le tableau de la recherche suit les consultations : nombre et « En
    /// cours », mis à jour au retour à la recherche (après une clôture).
    #[test]
    fn epuree_tableau_a_jour_apres_cloture() {
        let mut app = app();
        configure(&mut app);
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::ShowPatientList);
        let count = app.consultation_counts[&patient];
        assert!(count.in_progress);
        let total = count.total;
        let _ = app.update(Message::PatientSelected(patient));
        close_not_billed(&mut app, "Séance offerte");
        let _ = app.update(Message::Navigate(Page::Patients));
        let count = app.consultation_counts[&patient];
        assert!(!count.in_progress);
        assert_eq!(count.total, total);
    }

    /// « Ouverts récemment » : en tête à l'ouverture, sans doublon, 6 au plus,
    /// vidé au verrouillage puis complété par les dernières consultations.
    #[test]
    fn epuree_patients_recents() {
        let mut app = app();
        let ids: Vec<i64> = app.patients.iter().filter_map(|p| p.id).collect();
        assert!(ids.len() >= 7, "assez de patients de démonstration");
        for &id in ids.iter().take(7) {
            let _ = app.update(Message::PatientSelected(id));
        }
        let _ = app.update(Message::PatientSelected(ids[3]));
        assert_eq!(app.recent.len(), 6);
        assert_eq!(app.recent[0], ids[3]);
        assert_eq!(app.recent.iter().filter(|&&r| r == ids[3]).count(), 1);

        // Une consultation pour un patient : après reconnexion, il revient
        // par les dernières consultations.
        let _ = app.update(Message::PatientSelected(ids[5]));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "Cervicalgie");
        let _ = app.update(Message::Autosave);
        assert!(app.db.last_visits().unwrap().contains_key(&ids[5]));
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        assert!(app.recent.is_empty());
        login(&mut app, me, PASSWORD);
        let recent: Vec<i64> = app.recent_patients().iter().filter_map(|p| p.id).collect();
        assert!(recent.contains(&ids[5]), "{recent:?}");
        assert!(recent.len() <= 6);
        // Les récents ne s'affichent pas pendant une saisie.
        assert!(app.recent_shown());
        let _ = app.update(Message::SearchChanged("a".into()));
        assert!(!app.recent_shown());
    }

    /// Tous les groupes de la carte « Drapeaux » sont repliés par défaut,
    /// même avec un signe coché ; un clic déplie, un autre replie.
    #[test]
    fn epuree_drapeaux_replies_par_defaut() {
        let mut app = app();
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Editor(EditorMessage::PsyFlag(
            "jaune.kinesio",
            true,
        )));
        let editor = || app.editor.as_ref().unwrap();
        for key in ["rouge", "orange", "jaune", "bleu", "noir"] {
            assert!(!editor().group_open(key), "{key}");
        }
        let _ = app.update(Message::Editor(EditorMessage::PsyGroup("jaune")));
        assert!(app.editor.as_ref().unwrap().group_open("jaune"));
        let _ = app.update(Message::Editor(EditorMessage::PsyGroup("jaune")));
        assert!(!app.editor.as_ref().unwrap().group_open("jaune"));
    }

    /// Le menu du praticien s'ouvre en petit menu flottant (le rail ne
    /// change pas) ; Échap ou un clic à côté le ferme.
    #[test]
    fn menu_praticien_flottant() {
        let mut app = app();
        let _ = app.update(Message::ToggleUserMenu);
        assert!(app.user_block().menu_open);
        let _ = app.update(Message::Escape);
        assert!(!app.user_block().menu_open, "Échap ferme le menu");
        let _ = app.update(Message::ToggleUserMenu);
        let _ = app.update(Message::ToggleUserMenu);
        assert!(!app.user_block().menu_open, "un clic à côté le ferme");
        // Choisir une entrée ferme aussi le menu.
        let _ = app.update(Message::ToggleUserMenu);
        let _ = app.update(Message::Navigate(Page::Profile));
        assert!(!app.user_block().menu_open);
    }

    // ───── Spec 004 : connexion sans friction ─────

    /// Ce que ferait le démarrage : lire le trousseau pour le praticien
    /// présélectionné, puis traiter la lecture.
    fn startup_unlock(app: &mut Osteo, id: i64) {
        app.unlocking = true;
        let read = app.login_secrets.get(&app.login_key(id));
        let _ = app.update(Message::AutoUnlockRead(id, read));
    }

    /// Verrouille et renvoie l'identifiant du praticien connecté.
    fn locked(app: &mut Osteo) -> i64 {
        let me = app.practitioner_id().unwrap();
        let _ = app.update(Message::Lock);
        me
    }

    fn login_notice(app: &Osteo) -> Option<String> {
        match &app.screen {
            Screen::Login(form) => form.notice.clone(),
            _ => None,
        }
    }

    /// Active l'option dans le profil, avec ce mot de passe.
    fn enable_auto_unlock(app: &mut Osteo, password: &str) {
        let _ = app.update(Message::Navigate(Page::Profile));
        let _ = app.update(Message::Profile(ProfileMessage::AutoUnlockToggled(true)));
        let _ = app.update(Message::Profile(ProfileMessage::Changed(
            ProfileField::AutoUnlockPassword,
            password.into(),
        )));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::AutoUnlock)));
    }

    /// US1 : après « Verrouiller », l'écran de connexion garde le praticien
    /// présélectionné (le focus y est donné par la tâche renvoyée).
    #[test]
    fn connexion_verrouiller_garde_le_praticien() {
        let mut app = app();
        let me = locked(&mut app);
        assert!(matches!(&app.screen, Screen::Login(f) if f.selected == Some(me)));
    }

    #[test]
    fn connexion_sans_saisie_secret_valide() {
        let mut app = app();
        enable_auto_unlock(&mut app, PASSWORD);
        let me = locked(&mut app);
        assert!(matches!(
            app.login_secrets.get(&app.login_key(me)),
            Ok(Some(_))
        ));
        startup_unlock(&mut app, me);
        assert!(matches!(app.screen, Screen::Main), "connecté sans saisie");
        assert_eq!(app.practitioner_id(), Some(me));
        assert_eq!(app.page, Page::Dashboard);
    }

    /// Pendant la lecture, « Ouverture… » ; « Saisir mon mot de passe »
    /// n'attend pas, et la lecture arrivée ensuite ne connecte pas.
    #[test]
    fn connexion_sans_saisie_ouverture_puis_saisie() {
        let mut app = app();
        enable_auto_unlock(&mut app, PASSWORD);
        let me = locked(&mut app);
        app.unlocking = true;
        let _ = app.update(Message::SkipAutoUnlock);
        assert!(!app.unlocking);
        let read = app.login_secrets.get(&app.login_key(me));
        let _ = app.update(Message::AutoUnlockRead(me, read));
        assert!(matches!(app.screen, Screen::Login(_)), "pas de connexion");
    }

    #[test]
    fn connexion_sans_saisie_pas_de_secret() {
        let mut app = app();
        let me = locked(&mut app);
        startup_unlock(&mut app, me);
        assert!(matches!(app.screen, Screen::Login(_)));
        assert_eq!(login_notice(&app), None, "aucun message sans option");
    }

    #[test]
    fn connexion_sans_saisie_secret_perime() {
        let mut app = app();
        let me = locked(&mut app);
        let key = app.login_key(me);
        app.login_secrets.set(&key, "ancien-mot-de-passe").unwrap();
        startup_unlock(&mut app, me);
        assert!(matches!(app.screen, Screen::Login(_)));
        assert!(login_notice(&app).unwrap().contains("a changé"));
        assert_eq!(app.login_secrets.get(&key), Ok(None), "secret oublié");
        // Le message s'efface à la première saisie.
        let _ = app.update(Message::Auth(AuthMessage::LoginPassword("x".into())));
        assert_eq!(login_notice(&app), None);
    }

    #[test]
    fn connexion_sans_saisie_trousseau_indisponible() {
        let mut app = app();
        let me = locked(&mut app);
        app.login_secrets = Arc::new(crate::mail::secrets::BrokenSecrets);
        startup_unlock(&mut app, me);
        assert!(matches!(app.screen, Screen::Login(_)));
        assert!(login_notice(&app).unwrap().contains("trousseau"));
    }

    /// Le praticien a commencé à taper, ou en a choisi un autre : la lecture
    /// arrivée ensuite ne le connecte pas.
    #[test]
    fn connexion_sans_saisie_pas_si_on_tape_deja() {
        let mut app = app();
        enable_auto_unlock(&mut app, PASSWORD);
        let me = locked(&mut app);
        let _ = app.update(Message::Auth(AuthMessage::LoginPassword("mot".into())));
        startup_unlock(&mut app, me);
        assert!(matches!(app.screen, Screen::Login(_)));
    }

    /// « Verrouiller » ne relit jamais le trousseau (FR-008) : seul le
    /// démarrage le fait.
    #[test]
    fn connexion_sans_saisie_jamais_apres_verrouiller() {
        let mut app = app();
        enable_auto_unlock(&mut app, PASSWORD);
        let _ = app.update(Message::Lock);
        assert!(
            matches!(app.screen, Screen::Login(_)),
            "reste sur l'écran de connexion"
        );
    }

    #[test]
    fn connexion_sans_saisie_profil() {
        let mut app = app();
        let me = app.practitioner_id().unwrap();
        let key = app.login_key(me);
        // Mauvais mot de passe : rien n'est rangé.
        enable_auto_unlock(&mut app, "pas-le-bon");
        assert_eq!(app.login_secrets.get(&key), Ok(None));
        // Le bon : rangé.
        enable_auto_unlock(&mut app, PASSWORD);
        assert_eq!(app.login_secrets.get(&key), Ok(Some(PASSWORD.into())));
        assert!(app.profile_form.as_ref().unwrap().auto_unlock_known);
        // Changer de mot de passe : le secret suit.
        let new = "un-autre-mot-de-passe";
        for (field, value) in [
            (ProfileField::CurrentPassword, PASSWORD),
            (ProfileField::NewPassword, new),
            (ProfileField::ConfirmPassword, new),
        ] {
            let _ = app.update(Message::Profile(ProfileMessage::Changed(
                field,
                value.into(),
            )));
        }
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::Password)));
        assert_eq!(app.login_secrets.get(&key), Ok(Some(new.into())));
        // Désactiver : supprimé.
        let _ = app.update(Message::Profile(ProfileMessage::AutoUnlockToggled(false)));
        let _ = app.update(Message::Profile(ProfileMessage::Save(Section::AutoUnlock)));
        assert_eq!(app.login_secrets.get(&key), Ok(None));
    }

    /// Les clés distinguent les praticiens et les bases (FR-010).
    #[test]
    fn connexion_sans_saisie_cles_distinctes() {
        let mut app = app();
        assert_ne!(app.login_key(1), app.login_key(2));
        let first = app.login_key(1);
        app.db_key = "/tmp/essai.db".into();
        assert_ne!(app.login_key(1), first);
    }

    /// Spec 005 : une frappe ordinaire marque toujours la
    /// zone modifiée (enregistrement automatique, « Modifications non
    /// enregistrées »), dans la consultation, la fiche patient, les modèles
    /// et le modèle d'e-mail du profil.
    #[test]
    fn saisie_marque_la_zone_modifiee() {
        use crate::model::patient::LongText;
        let key = || Action::Edit(Edit::Insert('x'));
        let mut app = app();

        // Consultation.
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        let _ = app.update(Message::Autosave);
        assert!(!app.editor.as_ref().unwrap().dirty);
        let _ = app.update(Message::Editor(EditorMessage::Edit(
            TextField::Anamnesis,
            key(),
        )));
        assert!(app.editor.as_ref().unwrap().dirty);
        assert!(
            app.editor
                .as_ref()
                .unwrap()
                .text(TextField::Anamnesis)
                .contains('x')
        );

        // Fiche patient.
        let _ = app.update(Message::EditPatient);
        let _ = app.update(Message::Form(FormMessage::Edit(LongText::Hobbies, key())));
        assert!(app.form.as_ref().unwrap().is_modified());
        let _ = app.update(Message::Form(FormMessage::Cancel));

        // Modèle de consultation.
        let _ = app.update(Message::Navigate(Page::Templates));
        let form = app.templates_form.as_ref().expect("un modèle ouvert");
        assert!(!form.dirty);
        let _ = app.update(Message::Templates(TemplatesMessage::Edit(
            TextField::Anamnesis,
            key(),
        )));
        assert!(app.templates_form.as_ref().unwrap().dirty);

        // Modèle d'e-mail du profil.
        let _ = app.update(Message::Navigate(Page::Profile));
        assert!(!app.profile_form.as_ref().unwrap().has_unsaved_changes());
        let _ = app.update(Message::Profile(ProfileMessage::MailBody(key())));
        assert!(app.profile_form.as_ref().unwrap().has_unsaved_changes());
    }

    /// Spec 003, US2 : relire une ancienne séance puis revenir à celle en
    /// cours, sans rien perdre de ce qu'on y écrivait.
    #[test]
    fn epuree_ancienne_seance_et_retour() {
        let mut app = app();
        resize(&mut app, 1280.0);
        assert_eq!(app.layout().sessions, ui::layout::SessionsMode::Column);
        let patient = app.patients[0].id.unwrap();
        let _ = app.update(Message::PatientSelected(patient));
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "Ancienne");
        close_not_billed(&mut app, "Séance offerte");
        let old = stored(&app)[0].id.unwrap();

        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "En cours");
        let current = app.editor.as_ref().unwrap().id().unwrap();
        assert_ne!(current, old);

        let _ = app.update(Message::ConsultationSelected(old));
        assert_eq!(app.editor.as_ref().unwrap().id(), Some(old));
        let _ = app.update(Message::ConsultationSelected(current));
        assert_eq!(app.editor.as_ref().unwrap().id(), Some(current));
        assert!(
            stored(&app)
                .iter()
                .any(|c| c.id == Some(current) && c.text(TextField::Anamnesis).contains("En cours"))
        );
    }

    #[test]
    fn disposition_patients_retour_a_la_liste() {
        let (mut app, patient) = narrow_with_patient();
        assert!(!app.patient_list_requested);
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Anamnesis, "Cervicalgie");

        let _ = app.update(Message::ShowPatientList);
        assert!(app.patient_list_requested);
        assert!(
            !app.editor.as_ref().unwrap().dirty,
            "la consultation est enregistrée avant d'afficher la liste"
        );
        assert!(
            stored(&app)
                .iter()
                .any(|c| c.text(TextField::Anamnesis).contains("Cervicalgie"))
        );

        // Le même patient : retour au dossier, dans le même onglet.
        let _ = app.update(Message::PatientSelected(patient));
        assert!(!app.patient_list_requested);
        assert_eq!(app.tab, Tab::Consultations);
        assert!(app.editor.is_some());
    }

    #[test]
    fn disposition_formulaire_modifie_meme_patient_sans_question() {
        use crate::ui::patient_form::Field;
        let (mut app, patient) = narrow_with_patient();
        let _ = app.update(Message::EditPatient);
        let _ = app.update(Message::Form(FormMessage::Changed(
            Field::FirstName,
            "Modifié".into(),
        )));
        let _ = app.update(Message::ShowPatientList);
        let _ = app.update(Message::PatientSelected(patient));

        let form = app.form.as_ref().expect("le formulaire est toujours là");
        assert!(form.is_modified());
        assert_eq!(form.leaving_for, None);
        assert!(!app.patient_list_requested);
    }

    #[test]
    fn disposition_formulaire_modifie_autre_patient_pose_la_question() {
        use crate::ui::patient_form::Field;
        let (mut app, _) = narrow_with_patient();
        let other = other_patient(&app);
        let _ = app.update(Message::EditPatient);
        let _ = app.update(Message::Form(FormMessage::Changed(
            Field::FirstName,
            "Modifié".into(),
        )));
        let _ = app.update(Message::ShowPatientList);
        let _ = app.update(Message::PatientSelected(other));

        // Le formulaire réapparaît, avec « Abandonner la saisie ? ».
        assert_eq!(app.form.as_ref().unwrap().leaving_for, Some(other));
        assert!(!app.patient_list_requested);
    }

    #[test]
    fn disposition_liste_demandee_remise_a_zero() {
        let (mut app, _) = narrow_with_patient();
        let _ = app.update(Message::ShowPatientList);
        let _ = app.update(Message::NewPatient);
        assert!(!app.patient_list_requested);

        let _ = app.update(Message::ShowPatientList);
        let _ = app.update(Message::Navigate(Page::Invoices));
        assert!(!app.patient_list_requested);

        let _ = app.update(Message::Navigate(Page::Patients));
        let _ = app.update(Message::ShowPatientList);
        let _ = app.update(Message::Lock);
        assert!(!app.patient_list_requested);
    }

    #[test]
    fn disposition_fermeture_retient_la_taille() {
        let mut app = app();
        let path = app.dirs.window_state.clone();
        let _ = app.update(Message::WindowResized(iced::Size::new(1600.0, 1000.0)));
        let _ = app.update(Message::CloseRequested);
        let _ = app.update(Message::Quit { maximized: false });
        let saved = WindowState::load(&path);
        assert_eq!(
            saved,
            WindowState {
                width: 1600.0,
                height: 1000.0,
                maximized: false
            }
        );

        // Au lancement suivant, l'application repart de cette taille.
        // (`test_dirs` vide le dossier de test : on réécrit le fichier.)
        let dirs = test_dirs();
        saved.save(&dirs.window_state).unwrap();
        let app = Osteo::with_db(Db::open_in_memory().unwrap(), dirs);
        assert_eq!(app.window_size, iced::Size::new(1600.0, 1000.0));
    }

    #[test]
    fn disposition_fermeture_maximisee_garde_la_taille_d_avant() {
        let mut app = app();
        let _ = app.update(Message::WindowResized(iced::Size::new(1600.0, 1000.0)));
        let _ = app.update(Message::Quit { maximized: false });
        // Relancée, maximisée, puis fermée.
        let _ = app.update(Message::WindowResized(iced::Size::new(2560.0, 1440.0)));
        let _ = app.update(Message::Quit { maximized: true });
        let saved = WindowState::load(&app.dirs.window_state);
        assert_eq!(
            (saved.width, saved.height, saved.maximized),
            (1600.0, 1000.0, true)
        );
    }

    #[test]
    fn disposition_fenetre_trop_grande_pour_l_ecran() {
        let mut app = app();
        let _ = app.update(Message::WindowResized(iced::Size::new(3000.0, 2000.0)));
        let id = iced::window::Id::unique();
        let _ = app.update(Message::MonitorSize(
            id,
            Some(iced::Size::new(1920.0, 1080.0)),
        ));
        assert_eq!(app.window_size, iced::Size::new(1728.0, 972.0));
    }

    #[test]
    fn disposition_aller_retour_etroit_large_conserve_tout() {
        let (mut app, _) = patient_with_two_invoices();
        resize(&mut app, 960.0);
        let invoice = app.patient_invoices()[0].id.unwrap();
        let _ = app.update(Message::AskInvoicePayment(invoice));
        let _ = app.update(Message::ShowPatientList);

        resize(&mut app, 2560.0);
        resize(&mut app, 960.0);
        assert!(app.patient_list_requested, "toujours sur la liste");
        assert_eq!(app.confirm_paid, Some(invoice));
        assert_eq!(app.tab, Tab::Invoices);

        // Antécédents en cours de saisie : ils survivent au redimensionnement.
        let _ = app.update(Message::PatientSelected(app.selected.unwrap()));
        let _ = app.update(Message::TabSelected(Tab::History));
        let _ = app.update(Message::EditHistory);
        let _ = app.update(Message::History(HistoryMessage::Edit(
            crate::model::patient::HistoryField::ALL[0],
            Action::Edit(Edit::Insert('x')),
        )));
        resize(&mut app, 2560.0);
        resize(&mut app, 960.0);
        assert!(app.history_form.is_some());
    }

    #[test]
    fn disposition_dernier_champ_retenu_pour_le_focus() {
        let (mut app, _) = narrow_with_patient();
        let _ = app.update(Message::TabSelected(Tab::Consultations));
        let _ = app.update(Message::NewConsultation);
        type_text(&mut app, TextField::Treatment, "Manip");
        assert_eq!(
            app.editor.as_ref().unwrap().last_field,
            Some(TextField::Treatment)
        );
        // On tape dans la recherche : plus rien à refocaliser.
        let _ = app.update(Message::SearchChanged("a".into()));
        assert_eq!(app.editor.as_ref().unwrap().last_field, None);
    }

    // ───────────────────────── Curseur visible (spec 019) ─────────────────────────

    // ───────────────────────── Textes longs du patient (spec 020) ─────────────────────────

    /// Donne au patient sélectionné une valeur pour un texte du mode de vie,
    /// directement en base, puis recharge (comme après un import).
    fn set_long_text(app: &mut Osteo, field: crate::model::patient::LongText, value: &str) {
        let mut patient = app.selected_patient().unwrap().clone();
        *patient.long_text_mut(field) = value.to_string();
        app.db.update_patient(&patient).unwrap();
        app.reload_patients();
    }

    #[test]
    fn texte_long_l_en_tete_garde_ses_boutons() {
        use crate::model::patient::LongText;
        use crate::model::text::excerpt;
        let mut app = app();
        let note = format!(
            "{}\nDeuxième ligne\n\nTroisième ligne",
            "Allergie à l'ibuprofène et aux AINS, contre-indication aux manipulations cervicales "
                .repeat(3)
        );
        set_long_text(&mut app, LongText::ImportantInfo, &note);
        assert_eq!(app.selected_patient().unwrap().important_info, note);

        // L'en-tête n'en montre que le début, sur une ligne.
        let shown = excerpt(&note, ui::patient_view::NOTE_MAX);
        assert!(shown.truncated);
        assert!(shown.text.ends_with('…'));
        assert!(shown.text.chars().count() <= ui::patient_view::NOTE_MAX);
        assert!(!shown.text.contains('\n'));

        // L'affichage se construit à toutes les tailles, et « Modifier » marche.
        for (w, h) in [(960.0, 600.0), (1500.0, 1000.0)] {
            let _ = app.update(Message::WindowResized(iced::Size::new(w, h)));
            for tab in [Tab::Informations, Tab::Consultations] {
                let _ = app.update(Message::TabSelected(tab));
                let _ = app.view();
            }
        }
        let _ = app.update(Message::EditPatient);
        assert!(app.form.is_some(), "le formulaire s'ouvre malgré la note");
    }

    /// Tape du texte dans une zone de plusieurs lignes du formulaire patient
    /// (« \n » devient Entrée).
    fn type_long(app: &mut Osteo, field: crate::model::patient::LongText, value: &str) {
        for ch in value.chars() {
            let edit = if ch == '\n' {
                Edit::Enter
            } else {
                Edit::Insert(ch)
            };
            let _ = app.update(Message::Form(FormMessage::Edit(field, Action::Edit(edit))));
        }
    }

    #[test]
    fn texte_long_saisi_sur_plusieurs_lignes() {
        use crate::model::patient::LongText;
        let mut app = app();
        let id = app.selected.unwrap();
        let _ = app.update(Message::EditPatient);
        // On vide d'abord les loisirs éventuels du patient fictif.
        let _ = app.update(Message::Form(FormMessage::Edit(
            LongText::Hobbies,
            Action::SelectAll,
        )));
        let _ = app.update(Message::Form(FormMessage::Edit(
            LongText::Hobbies,
            Action::Edit(Edit::Delete),
        )));
        type_long(&mut app, LongText::Hobbies, "Course à pied\nNatation");
        assert!(app.form.as_ref().unwrap().is_modified());
        let _ = app.update(Message::Form(FormMessage::Save));
        assert!(app.form.is_none(), "{:?}", app.error());
        let stored = app.db.patients().unwrap();
        let p = stored.iter().find(|p| p.id == Some(id)).unwrap();
        assert_eq!(p.hobbies, "Course à pied\nNatation");

        // Rouvert : rien de modifié, on peut changer de patient sans question.
        let _ = app.update(Message::EditPatient);
        assert!(!app.form.as_ref().unwrap().is_modified());
        let other = other_patient(&app);
        let _ = app.update(Message::PatientSelected(other));
        assert!(
            app.form.is_none(),
            "formulaire intact : fermé sans question"
        );
    }

    #[test]
    fn texte_long_blancs_de_fin_retires() {
        use crate::model::patient::LongText;
        let mut app = app();
        let id = app.selected.unwrap();
        set_long_text(&mut app, LongText::ImportantInfo, "");
        let _ = app.update(Message::EditPatient);
        type_long(&mut app, LongText::ImportantInfo, "  Note   \n\n");
        let _ = app.update(Message::Form(FormMessage::Save));
        let stored = app.db.patients().unwrap();
        let p = stored.iter().find(|p| p.id == Some(id)).unwrap();
        assert_eq!(p.important_info, "  Note", "seule la fin est nettoyée");
    }

    #[test]
    fn texte_long_clic_ne_modifie_pas() {
        use crate::model::patient::LongText;
        let mut app = app();
        let _ = app.update(Message::EditPatient);
        let _ = app.update(Message::Form(FormMessage::Edit(
            LongText::Job,
            Action::Click(iced::Point::ORIGIN),
        )));
        assert!(!app.form.as_ref().unwrap().is_modified());
    }

    #[test]
    fn texte_long_profession_complete_dans_informations() {
        use crate::model::patient::LongText;
        use crate::model::text::excerpt;
        let mut app = app();
        let job = format!(
            "{}\nà mi-temps",
            "Kinésithérapeute et préparatrice physique ".repeat(3)
        );
        set_long_text(&mut app, LongText::Job, &job);
        assert_eq!(
            app.selected_patient().unwrap().job,
            job,
            "relue à l'identique"
        );
        let shown = excerpt(&job, ui::patient_view::JOB_MAX);
        assert!(shown.truncated && shown.text.ends_with('…'));
        assert!(shown.text.chars().count() <= ui::patient_view::JOB_MAX);
        let _ = app.update(Message::TabSelected(Tab::Informations));
        let _ = app.view();
    }

    // ───────────────────────── Animations ─────────────────────────

    mod animations {
        use super::*;

        /// Avance l'horloge des animations comme le ferait une image.
        fn frame_after(app: &mut Osteo, ms: u64) {
            let at = app.now + Duration::from_millis(ms);
            let _ = app.update(Message::Frame(at));
        }

        #[test]
        fn changer_de_page_lance_la_pastille_sans_retarder_la_page() {
            let mut app = app();
            let _ = app.update(Message::Navigate(Page::Dashboard));
            frame_after(&mut app, 500);
            let _ = app.update(Message::Navigate(Page::Invoices));
            // La page a déjà changé ; seule la pastille est en route.
            assert_eq!(app.page, Page::Invoices);
            assert!(app.wants_frames());
            frame_after(&mut app, 500);
            assert!(!app.wants_frames(), "au repos : plus d'images");
        }

        #[test]
        fn le_theme_choisi_passe_par_un_fondu_qui_finit_juste() {
            let mut app = app();
            let _ = app.update(Message::Navigate(Page::Profile));
            frame_after(&mut app, 500);
            let _ = app.update(Message::Profile(ProfileMessage::ThemePicked(
                ThemeName::Sombre,
            )));
            assert_eq!(app.theme.theme, ThemeName::Sombre);
            assert!(app.wants_frames());
            assert!(!std::ptr::eq(app.colors(), ThemeName::Sombre.colors()));
            frame_after(&mut app, 500);
            assert!(std::ptr::eq(app.colors(), ThemeName::Sombre.colors()));
            assert!(!app.wants_frames());
        }

        #[test]
        fn l_accent_choisi_passe_par_un_fondu() {
            let mut app = app();
            let _ = app.update(Message::Navigate(Page::Profile));
            frame_after(&mut app, 500);
            pick_accent(&mut app, Hue::Rose);
            let rose = Look::new(ThemeName::Clair, Some(Hue::Rose));
            assert_eq!(app.theme, rose);
            assert!(app.wants_frames());
            assert!(!std::ptr::eq(app.colors(), rose.colors()));
            frame_after(&mut app, 500);
            assert!(std::ptr::eq(app.colors(), rose.colors()));
            assert!(!app.wants_frames());
        }

        #[test]
        fn sans_animation_l_accent_change_d_un_coup() {
            let mut app = app();
            let _ = app.update(Message::Navigate(Page::Profile));
            let _ = app.update(Message::Profile(ProfileMessage::AnimationsPicked(
                ui::profile_view::AnimationChoice::Aucune,
            )));
            pick_accent(&mut app, Hue::Violet);
            let violet = Look::new(ThemeName::Clair, Some(Hue::Violet));
            assert!(std::ptr::eq(app.colors(), violet.colors()));
            assert!(!app.wants_frames());
        }

        #[test]
        fn la_connexion_applique_le_theme_sans_fondu() {
            let mut app = app();
            let me = app.practitioner_id().unwrap();
            let mut p = app.db.practitioner(me).unwrap();
            p.profile.theme = "dracula".into();
            app.db.update_practitioner(&p).unwrap();
            let _ = app.update(Message::Lock);
            login(&mut app, me, PASSWORD);
            assert!(std::ptr::eq(app.colors(), ThemeName::Dracula.colors()));
            assert!(!app.wants_frames());
        }

        #[test]
        fn avec_aucune_animation_tout_est_instantane() {
            let mut app = app();
            let me = app.practitioner_id().unwrap();
            let _ = app.update(Message::Navigate(Page::Profile));
            let _ = app.update(Message::Profile(ProfileMessage::AnimationsPicked(
                ui::profile_view::AnimationChoice::Aucune,
            )));
            assert!(
                !app.db
                    .practitioner(me)
                    .unwrap()
                    .profile
                    .animations_enabled()
            );
            let _ = app.update(Message::Profile(ProfileMessage::ThemePicked(
                ThemeName::Nord,
            )));
            assert!(std::ptr::eq(app.colors(), ThemeName::Nord.colors()));
            let _ = app.update(Message::Navigate(Page::Invoices));
            let _ = app.update(Message::ToggleUserMenu);
            assert!(!app.wants_frames());

            // Le réglage survit au verrouillage.
            let _ = app.update(Message::Lock);
            login(&mut app, me, PASSWORD);
            assert!(!app.motion.enabled());
        }

        #[test]
        fn un_groupe_de_drapeaux_se_deplie_puis_se_replie() {
            let mut app = app();
            let patient = app.patients[0].id.unwrap();
            let _ = app.update(Message::PatientSelected(patient));
            let _ = app.update(Message::TabSelected(Tab::Consultations));
            let _ = app.update(Message::NewConsultation);
            frame_after(&mut app, 500);
            let _ = app.update(Message::Editor(EditorMessage::PsyGroup("jaune")));
            let editor = app.editor.as_ref().unwrap();
            assert!(editor.group_open("jaune"), "l'état change tout de suite");
            assert!(editor.group_progress("jaune") < 1.0);
            assert!(app.wants_frames());
            frame_after(&mut app, 500);
            assert_eq!(app.editor.as_ref().unwrap().group_progress("jaune"), 1.0);
            assert!(!app.wants_frames());

            // Repli : le contenu reste dessiné le temps de se replier.
            let _ = app.update(Message::Editor(EditorMessage::PsyGroup("jaune")));
            let editor = app.editor.as_ref().unwrap();
            assert!(!editor.group_open("jaune"));
            assert!(editor.group_progress("jaune") > 0.0);
            let _ = app.view();
            frame_after(&mut app, 500);
            assert_eq!(app.editor.as_ref().unwrap().group_progress("jaune"), 0.0);
        }

        #[test]
        fn entree_ouvre_la_ligne_visee_pendant_le_glissement() {
            let mut app = app();
            let _ = app.update(Message::Navigate(Page::Patients));
            let _ = app.update(Message::SearchChanged("a".into()));
            let visible: Vec<i64> = app.visible_patients().iter().filter_map(|p| p.id).collect();
            assert!(visible.len() >= 3, "assez de patients de démonstration");
            let _ = app.update(Message::SearchMove(1));
            let _ = app.update(Message::SearchMove(1));
            // Le surlignage est encore en route vers la 3e ligne…
            assert!(app.motion.search_position(app.now) < 2.0);
            let _ = app.view();
            // … mais Entrée ouvre bien la 3e.
            let _ = app.update(Message::SearchSubmit);
            assert_eq!(app.selected, Some(visible[2]));
        }

        #[test]
        fn une_fenetre_qui_s_ouvre_entre_en_fondu() {
            let mut app = app();
            let patient = app.patients[0].id.unwrap();
            let _ = app.update(Message::PatientSelected(patient));
            frame_after(&mut app, 500);
            let _ = app.update(Message::DeletePatient(DeleteMessage::Open));
            assert!(app.dialog_open());
            assert!(app.motion.dialog_progress(app.now) < 1.0);
            assert!(app.wants_frames());
            let _ = app.view();
            frame_after(&mut app, 500);
            assert_eq!(app.motion.dialog_progress(app.now), 1.0);
        }

        #[test]
        fn verrouiller_termine_les_animations() {
            let mut app = app();
            let _ = app.update(Message::ToggleUserMenu);
            assert!(app.wants_frames());
            let _ = app.update(Message::Lock);
            assert!(!app.wants_frames());
        }

        #[test]
        fn le_menu_du_praticien_reste_dessine_pendant_sa_fermeture() {
            let mut app = app();
            let _ = app.update(Message::ToggleUserMenu);
            frame_after(&mut app, 500);
            let _ = app.update(Message::ToggleUserMenu);
            assert!(!app.user_menu_open);
            assert!(app.motion.user_menu_visible(false, app.now));
            let _ = app.view();
        }
    }
}
