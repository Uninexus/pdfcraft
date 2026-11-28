//! Protect Using Password (Acrobat's simplified dialog, screenshot 13b), with the classic
//! Password Security settings behind "Advanced Options" (compatibility, what to encrypt,
//! printing, changes, copying, screen readers). Execution plan M8.1.

use craft::ui::buttons::Button;
use craft::ui::choice::{Checkbox, Radio, RadioGroup};
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::controls::disclosure::Disclosure;
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Row;
use craft::ui::patterns::form_dialogs::{FormDialog, PasswordFields};
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Label;
use craft::ui::style::TypeRole;
use craft::ui::text::TextField;
use egui::Ui;
use pdfcraft_engine::security_policy::{SecurityPolicy, find_policy, save_policy};
use pdfcraft_engine::{Algorithm, Changes, Edit, Printing, Protection};

use crate::PdfCraftApp;

/// The dialog's state while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct ProtectDraft {
    /// `true`: password required for Viewing; `false`: for Editing.
    pub viewing: bool,
    pub password: String,
    pub confirm: String,
    pub advanced: bool,
    pub protection: Protection,
    /// The saved security policies, as this dialog shows them.
    pub policies: Vec<SecurityPolicy>,
    /// The policy chosen from them.
    pub picked: Option<usize>,
    /// The name to save the settings under.
    pub policy_name: String,
    /// Policies were saved or deleted here and the app has not taken them yet.
    pub policies_changed: bool,
    /// Why the last Save was refused.
    pub policy_error: Option<String>,
}

impl Default for ProtectDraft {
    fn default() -> Self {
        Self {
            viewing: true,
            password: String::new(),
            confirm: String::new(),
            advanced: false,
            protection: Protection::default(),
            policies: Vec::new(),
            picked: None,
            policy_name: String::new(),
            policies_changed: false,
            policy_error: None,
        }
    }
}

impl Drop for ProtectDraft {
    fn drop(&mut self) {
        use zeroize::Zeroize as _;
        self.password.zeroize();
        self.confirm.zeroize();
        if let Some(pw) = &mut self.protection.open_password {
            pw.zeroize();
        }
        if let Some(pw) = &mut self.protection.permissions_password {
            pw.zeroize();
        }
    }
}

impl ProtectDraft {
    /// Why Apply is disabled, if it is.
    pub fn problem(&self) -> Option<&'static str> {
        if self.password.is_empty() {
            Some("Type a password.")
        } else if self.password != self.confirm {
            Some("The passwords don't match.")
        } else if self.protection.algorithm != pdfcraft_engine::Algorithm::Aes256 && !self.password.chars().all(|c| (' '..='~').contains(&c)) {
            Some("This compatibility level supports only plain ASCII passwords.")
        } else {
            None
        }
    }

    /// Take the settings of policy `index`; the passwords typed stay.
    pub fn use_policy(&mut self, index: usize) {
        let Some(policy) = self.policies.get(index) else { return };
        self.viewing = policy.viewing;
        self.protection = policy.settings().clone();
        self.policy_name = policy.name.clone();
        self.picked = Some(index);
        self.policy_error = None;
    }

    /// Keep the settings shown as a policy called `policy_name`.
    pub fn save_as_policy(&mut self) {
        let saved = SecurityPolicy::new(&self.policy_name, self.viewing, &self.protection).and_then(|policy| {
            let name = policy.name.clone();
            save_policy(&mut self.policies, policy).map(|()| name)
        });
        match saved {
            Ok(name) => {
                self.picked = find_policy(&self.policies, &name).and_then(|p| self.policies.iter().position(|q| q == p));
                self.policies_changed = true;
                self.policy_error = None;
            }
            Err(why) => self.policy_error = Some(why),
        }
    }

    /// Delete the chosen policy.
    pub fn delete_policy(&mut self) {
        if let Some(index) = self.picked.take().filter(|i| *i < self.policies.len()) {
            self.policies.remove(index);
            self.policy_name.clear();
            self.policies_changed = true;
        }
    }

    /// The edit Apply makes.
    pub fn edit(&self) -> Edit {
        let mut p = self.protection.clone();
        if self.viewing {
            p.open_password = Some(self.password.clone());
            p.permissions_password = None;
        } else {
            p.open_password = None;
            p.permissions_password = Some(self.password.clone());
        }
        Edit::Protect(p)
    }
}

/// Protect Using Password, owned by the dialog host. The draft, passwords included, dies with the dialog.
pub(crate) struct ProtectDialog {
    id: DialogId,
    draft: ProtectDraft,
}

impl ProtectDialog {
    fn new(policies: Vec<SecurityPolicy>) -> Self {
        let mut draft = ProtectDraft::default();
        draft.policies = policies;
        ProtectDialog { id: dialog_id("protect"), draft }
    }
}

fn text(s: &str) -> String {
    tl!(s).to_string()
}

/// The dialog's rows; returns whether Apply can be pressed.
fn body(ui: &mut Ui, d: &mut ProtectDraft) -> bool {
    let error = d.problem().filter(|_| !d.password.is_empty() || !d.confirm.is_empty()).map(|p| Label::from(text(p)));
    if !d.policies.is_empty() {
        policy_choice(ui, d);
    }
    let requires = text("Requires user to enter a password for:");
    Field::new(requires.clone()).show(ui, |ui, _| {
        RadioGroup::new(requires.clone(), Bind::bound(&mut d.viewing)).show(ui, |ui, _| {
            Radio::new(true).label(text("Viewing")).show(ui);
            Radio::new(false).label(text("Editing")).show(ui);
        });
    });
    PasswordFields::new(text("Type Password"), Bind::bound(&mut d.password)).confirm(Bind::bound(&mut d.confirm)).error(error).show(ui);
    let advanced = text("Advanced Options");
    Row::new().show(ui, |ui, _| {
        Disclosure::new(Bind::bound(&mut d.advanced)).label(advanced.clone()).show(ui);
        Text::new(advanced.clone()).show(ui);
    });
    if d.advanced {
        advanced_rows(ui, d);
    }
    policy_rows(ui, d);
    let note = if d.viewing {
        text("Anyone opening the document will need this password. It's applied when you save.")
    } else {
        text("The document opens without a password; this password is needed to change the restrictions. It's applied when you save.")
    };
    Text::new(note).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    d.problem().is_none()
}

/// The saved policies to take settings from.
fn policy_choice(ui: &mut Ui, d: &mut ProtectDraft) {
    let mut entries = vec![Entry::new(None, text("None"))];
    entries.extend(d.policies.iter().enumerate().map(|(i, p)| Entry::new(Some(i), p.name.clone())));
    let label = text("Security policy");
    let mut chosen = None;
    Field::new(label.clone()).show(ui, |ui, _| {
        chosen = Select::new(label.clone(), Bind::given(d.picked), &entries).show(ui).value().copied();
    });
    match chosen {
        Some(Some(index)) => d.use_policy(index),
        Some(None) => d.picked = None,
        None => {}
    }
}

/// Keep the settings shown as a policy, or delete the chosen one.
fn policy_rows(ui: &mut Ui, d: &mut ProtectDraft) {
    let label = text("Policy name");
    // The field keeps its Enter: it saves the policy, and never presses Apply.
    let name = TextField::new(label.clone(), Bind::bound(&mut d.policy_name)).placeholder(label.clone()).submits().show(ui);
    let (mut save, mut delete) = (name.submitted && !d.policy_name.trim().is_empty(), false);
    Row::new().show(ui, |ui, _| {
        save |= Button::new(text("Save as policy")).enabled(!d.policy_name.trim().is_empty()).show(ui).clicked();
        delete = Button::new(text("Delete policy")).enabled(d.picked.is_some()).show(ui).clicked();
    });
    if save {
        d.save_as_policy();
    }
    if delete {
        d.delete_policy();
    }
    if let Some(why) = &d.policy_error {
        Text::new(why.clone()).show(ui);
    }
    Text::new(text("A policy keeps these settings, never a password.")).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
}

/// The classic Password Security settings.
fn advanced_rows(ui: &mut Ui, d: &mut ProtectDraft) {
    use Algorithm as A;
    let viewing = d.viewing;
    let p = &mut d.protection;
    let algos = [
        Entry::new(A::Aes256, text("Acrobat X and later (256-bit AES)")),
        Entry::new(A::Aes128, text("Acrobat 7.0 and later (128-bit AES)")),
        Entry::new(A::Rc4_128, text("Acrobat 5.0 and later (128-bit RC4)")),
        Entry::new(A::Rc4_40, text("Acrobat 3.0 and later (40-bit RC4)")),
    ];
    let label = text("Compatibility");
    Field::new(label.clone()).show(ui, |ui, _| {
        if let Some(a) = Select::new(label.clone(), Bind::given(p.algorithm), &algos).show(ui).value().copied() {
            p.algorithm = a;
        }
    });
    // Unencrypted metadata needs crypt filters (Acrobat 6.0 and later), which RC4 lacks.
    let rc4 = p.algorithm == A::Rc4_40 || p.algorithm == A::Rc4_128;
    if rc4 {
        p.encrypt_metadata = true;
    }
    let mut what = vec![Entry::new(true, text("All document contents"))];
    if !rc4 {
        what.push(Entry::new(false, text("All document contents except metadata")));
    }
    let label = text("Encrypt");
    Field::new(label.clone()).show(ui, |ui, _| {
        if let Some(all) = Select::new(label.clone(), Bind::given(p.encrypt_metadata), &what).show(ui).value().copied() {
            p.encrypt_metadata = all;
        }
    });
    if viewing {
        return;
    }
    let printing = [
        Entry::new(Printing::None, text("None")),
        Entry::new(Printing::Low, text("Low Resolution (150 dpi)")),
        Entry::new(Printing::High, text("High Resolution")),
    ];
    let label = text("Printing allowed");
    Field::new(label.clone()).show(ui, |ui, _| {
        if let Some(v) = Select::new(label.clone(), Bind::given(p.printing), &printing).show(ui).value().copied() {
            p.printing = v;
        }
    });
    let changes = [
        Entry::new(Changes::None, text("None")),
        Entry::new(Changes::Pages, text("Inserting, deleting, and rotating pages")),
        Entry::new(Changes::FillSign, text("Filling in form fields and signing existing signature fields")),
        Entry::new(Changes::CommentFillSign, text("Commenting, filling in form fields, and signing existing signature fields")),
        Entry::new(Changes::AnyExceptExtract, text("Any except extracting pages")),
    ];
    let label = text("Changes allowed");
    Field::new(label.clone()).show(ui, |ui, _| {
        if let Some(v) = Select::new(label.clone(), Bind::given(p.changes), &changes).show(ui).value().copied() {
            p.changes = v;
        }
    });
    Checkbox::new(Bind::bound(&mut p.copy)).label(text("Enable copying of text, images, and other content")).show(ui);
    Checkbox::new(Bind::bound(&mut p.accessibility)).label(text("Enable text access for screen reader devices for the visually impaired")).show(ui);
}

impl StackDialog for ProtectDialog {
    type Result = ProtectDraft;

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<ProtectDraft>> {
        let problem = self.draft.problem();
        let mut form = FormDialog::new(text("Protect Using Password"), Bind::bound(&mut self.draft)).ok_label(text("Apply"));
        if let Some(problem) = problem {
            form = form.ok_reason(text(problem));
        }
        let shown = form.show(ui, |ui, _, draft| body(ui, draft));
        match (shown.accepted, shown.closed) {
            (Some(draft), _) => Some(DialogResult::Ok(draft)),
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }
}

impl PdfCraftApp {
    /// Opens Protect Using Password with an empty draft.
    pub(crate) fn open_protect(&mut self) {
        // PLAN: assumed `fn open<D: StackDialog>(app: &mut PdfCraftApp, dialog: D)` (pdf-hub-w2)
        crate::dialogs::host::open(self, ProtectDialog::new(self.security_policies.clone()));
    }

    /// Applies the draft of a Protect dialog that finished with Apply.
    pub(crate) fn protect_pass(&mut self, ctx: &egui::Context) {
        // Policies saved or deleted in the open dialog are kept at once, whatever it ends with.
        if let Some(dialog) = self.dialogs.get_mut_by_id::<ProtectDialog>(dialog_id("protect"))
            && std::mem::take(&mut dialog.draft.policies_changed)
        {
            self.security_policies = dialog.draft.policies.clone();
        }
        // PLAN: assumed `self.dialogs: DialogHost` with `fn take<D: StackDialog>(&mut self) -> Option<DialogResult<D::Result>>` (pdf-hub-w1 field, pdf-hub-w2 host)
        if let Some(DialogResult::Ok(draft)) = self.dialogs.take::<ProtectDialog>()
            && self.apply_edit(ctx, draft.edit())
        {
            self.notify_tr("Password protection will be applied when you save");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn drafts_validate_and_map_to_the_right_password() {
        let mut d = ProtectDraft::default();
        assert!(d.problem().is_some());
        d.password = "abc".into();
        d.confirm = "abd".into();
        assert_eq!(d.problem(), Some("The passwords don't match."));
        d.confirm = "abc".into();
        assert_eq!(d.problem(), None);
        match d.edit() {
            Edit::Protect(p) => assert_eq!((p.open_password.as_deref(), p.permissions_password), (Some("abc"), None)),
            other => panic!("{other:?}"),
        }
        d.viewing = false;
        match d.edit() {
            Edit::Protect(p) => assert_eq!((p.open_password, p.permissions_password.as_deref()), (None, Some("abc"))),
            other => panic!("{other:?}"),
        }
    }

    /// Types into the password field `label`: its input, not the field group or its label that share the name.
    fn type_into(h: &mut Harness<'static, PdfCraftApp>, label: &str, text: &str) {
        use egui::accesskit::Role;
        h.get_by(|n| n.label().as_deref() == Some(label) && matches!(n.role(), Role::PasswordInput | Role::TextInput)).click();
        h.run_steps(2);
        h.get_by(|n| n.label().as_deref() == Some(label) && matches!(n.role(), Role::PasswordInput | Role::TextInput)).type_text(text);
        h.run_steps(2);
    }

    fn open_and_fill(h: &mut Harness<'static, PdfCraftApp>, password: &str) {
        h.state_mut().open_protect();
        h.run_steps(2);
        type_into(h, "Type Password", password);
        type_into(h, "Re-type Password", password);
        assert!(h.query_by(|n| n.label().as_deref() == Some("Apply") && !n.is_disabled()).is_some(), "matching passwords enable Apply");
    }

    fn assert_fresh(h: &mut Harness<'static, PdfCraftApp>) {
        h.state_mut().open_protect();
        h.run_steps(2);
        assert!(
            h.query_by(|n| n.label().as_deref() == Some("Apply") && n.is_disabled()).is_some(),
            "a reopened dialog starts with empty passwords, so Apply is disabled"
        );
    }

    #[test]
    fn closing_the_protect_dialog_clears_the_password_draft() {
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            {
                let mut app = PdfCraftApp::for_unit_tests();
                app.set_option(&cc.egui_ctx, "language", "en").unwrap();
                app
            }
        });

        open_and_fill(&mut h, "TopSecret123!");
        h.get_by_label("Cancel").click();
        h.run_steps(2);
        assert!(h.query_by_label("Apply").is_none(), "Cancel closes the dialog");
        assert_fresh(&mut h);

        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(h.query_by_label("Apply").is_none(), "Escape closes the dialog");

        open_and_fill(&mut h, "AnotherSecret!");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(h.query_by_label("Apply").is_none());
        assert_fresh(&mut h);
    }

    fn policy_harness() -> Harness<'static, PdfCraftApp> {
        Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            let mut app = PdfCraftApp::for_unit_tests();
            app.set_option(&cc.egui_ctx, "language", "en").unwrap();
            app
        })
    }

    fn open_dialog(h: &mut Harness<'static, PdfCraftApp>) {
        h.state_mut().open_protect();
        h.run_steps(3);
    }

    fn name_policy(h: &mut Harness<'static, PdfCraftApp>, name: &str) {
        use egui::accesskit::Role;
        let field = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.label().as_deref() == Some("Policy name") && n.role() == Role::TextInput;
        h.get_by(field).click();
        h.run_steps(2);
        h.get_by(field).type_text(name);
        h.run_steps(2);
    }

    fn draft<'a>(h: &'a mut Harness<'static, PdfCraftApp>) -> &'a ProtectDraft {
        &h.state_mut().dialogs.get_mut_by_id::<ProtectDialog>(dialog_id("protect")).expect("the dialog is open").draft
    }

    fn kept(h: &Harness<'static, PdfCraftApp>) -> Vec<(String, bool)> {
        h.state().security_policies.iter().map(|p| (p.name.clone(), p.viewing)).collect()
    }

    #[test]
    fn enter_in_the_policy_name_saves_the_policy_and_does_not_protect() {
        let mut h = policy_harness();
        open_and_fill(&mut h, "TopSecret123!");
        name_policy(&mut h, "Client copies");
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert!(h.query_by_label("Apply").is_some(), "the dialog stays open");
        assert_eq!(kept(&h), [("Client copies".to_string(), true)]);
        assert!(!h.state().security_policies[0].to_json().to_string().contains("TopSecret"));
    }

    #[test]
    fn a_policy_is_saved_chosen_from_the_list_and_deleted_in_the_dialog() {
        use egui::accesskit::Role;
        let mut h = policy_harness();
        open_dialog(&mut h);
        h.get_by_label("Editing").click();
        h.run_steps(2);
        name_policy(&mut h, "Client copies");
        h.get_by_label("Save as policy").click();
        h.run_steps(3);
        // Cancel: the policy stays.
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert_eq!(kept(&h), [("Client copies".to_string(), false)]);

        open_dialog(&mut h);
        assert!(draft(&mut h).viewing && draft(&mut h).picked.is_none());
        h.get_by_role_and_label(Role::ComboBox, "Security policy").click();
        h.run_steps(3);
        h.get_by_label("Client copies").click();
        h.run_steps(3);
        let chosen = draft(&mut h);
        assert_eq!((chosen.picked, chosen.viewing, chosen.policy_name.as_str()), (Some(0), false, "Client copies"));
        assert!(chosen.password.is_empty(), "the policy sets what the password is for, not the password");

        h.get_by_label("Delete policy").click();
        h.run_steps(3);
        assert_eq!(draft(&mut h).picked, None);
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert!(kept(&h).is_empty(), "{:?}", kept(&h));
    }
}
