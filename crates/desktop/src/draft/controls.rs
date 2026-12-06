use career_domain::{
    ApplicationDraft, ApplicationFields, ApplicationStatus, CivilDate, ValidationError,
    format_salary, parse_salary,
};
use gpui_kit::component::{
    ActiveTheme,
    form::Field,
    input::{Input, InputState, Textarea, TextareaState},
    select::{SearchableVec, Select, SelectItem, SelectState},
};
use gpui_kit::{App, AppContext, Context, Entity, SharedString, Window};
use gpui_kit::{ParentElement, Styled, div};

#[derive(Clone)]
pub(super) struct Choice {
    pub code: &'static str,
    pub label: &'static str,
}
impl SelectItem for Choice {
    type Value = &'static str;
    fn title(&self) -> SharedString {
        self.label.into()
    }
    fn value(&self) -> &&'static str {
        &self.code
    }
}
type Choices = Entity<SelectState<SearchableVec<Choice>>>;
pub(crate) const STATUSES: &[(&str, &str)] = &[
    ("saved", "À candidater"),
    ("applied", "Envoyée"),
    ("waiting", "En attente"),
    ("interviewing", "Entretien"),
    ("offer_received", "Offre reçue"),
    ("accepted", "Acceptée"),
    ("rejected", "Refusée"),
    ("withdrawn", "Retirée"),
];
pub(crate) const CONTRACTS: &[(&str, &str)] = &[
    ("other", "Autre / non précisé"),
    ("permanent", "CDI"),
    ("fixed_term", "CDD"),
    ("vie", "VIE"),
    ("internship", "Stage"),
    ("apprenticeship", "Alternance"),
    ("temporary", "Intérim"),
    ("freelance", "Freelance"),
    ("try_and_hire", "Try & Hire"),
];
const REMOTE: &[(&str, &str)] = &[
    ("", "Non précisé"),
    ("onsite", "Sur site"),
    ("hybrid", "Hybride"),
    ("remote", "À distance"),
];
const CURRENCIES: &[(&str, &str)] = &[
    ("", "Non précisée"),
    ("EUR", "EUR — Euro"),
    ("CHF", "CHF — Franc suisse"),
    ("USD", "USD — Dollar américain"),
    ("GBP", "GBP — Livre sterling"),
    ("CAD", "CAD — Dollar canadien"),
];
pub(super) struct Controls {
    pub title: Entity<InputState>,
    pub url: Entity<InputState>,
    pub applied: Entity<InputState>,
    pub start: Entity<InputState>,
    pub country: Entity<InputState>,
    pub city: Entity<InputState>,
    pub source: Entity<InputState>,
    pub minimum: Entity<InputState>,
    pub maximum: Entity<InputState>,
    pub interest: Entity<InputState>,
    pub description: Entity<TextareaState>,
    pub notes: Entity<TextareaState>,
    pub status: Choices,
    pub contract: Choices,
    pub remote: Choices,
    pub currency: Choices,
    baseline: Vec<String>,
}
fn input(
    value: String,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<super::DraftView>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}
fn choices(
    items: &'static [(&'static str, &'static str)],
    value: &'static str,
    window: &mut Window,
    cx: &mut Context<super::DraftView>,
) -> Choices {
    cx.new(|cx| {
        let mut state = SelectState::new(
            SearchableVec::new(
                items
                    .iter()
                    .map(|(code, label)| Choice { code, label })
                    .collect::<Vec<_>>(),
            ),
            None,
            window,
            cx,
        );
        state.set_selected_value(&value, window, cx);
        state
    })
}
impl Controls {
    pub fn new(
        draft: Option<&ApplicationDraft>,
        window: &mut Window,
        cx: &mut Context<super::DraftView>,
    ) -> Self {
        let fields = draft
            .map(|draft| draft.fields().clone())
            .unwrap_or_default();
        let mut this = Self {
            title: input(
                draft
                    .map(|draft| draft.title().as_str().to_owned())
                    .unwrap_or_default(),
                "Intitulé du poste",
                window,
                cx,
            ),
            url: input(
                fields.offer_url.unwrap_or_default(),
                "https://…",
                window,
                cx,
            ),
            applied: input(
                draft
                    .and_then(|draft| draft.applied_date())
                    .map(crate::applications::french_date)
                    .unwrap_or_default(),
                "JJ/MM/AAAA",
                window,
                cx,
            ),
            start: input(
                fields
                    .start_date
                    .map(crate::applications::french_date)
                    .unwrap_or_default(),
                "JJ/MM/AAAA",
                window,
                cx,
            ),
            country: input(fields.country.unwrap_or_default(), "FR, CH…", window, cx),
            city: input(fields.city.unwrap_or_default(), "", window, cx),
            source: input(
                fields.source.unwrap_or_default(),
                "Site carrière, recommandation…",
                window,
                cx,
            ),
            minimum: input(format_salary(fields.salary_min), "45000,00", window, cx),
            maximum: input(format_salary(fields.salary_max), "55000,00", window, cx),
            interest: input(
                fields
                    .interest
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                "1 à 5",
                window,
                cx,
            ),
            description: cx
                .new(|cx| TextareaState::new(window, cx).default_value(fields.description)),
            notes: cx.new(|cx| TextareaState::new(window, cx).default_value(fields.notes)),
            status: choices(
                STATUSES,
                draft
                    .map(|draft| draft.status().as_str())
                    .unwrap_or("saved"),
                window,
                cx,
            ),
            contract: choices(CONTRACTS, fields.contract_type.as_str(), window, cx),
            remote: choices(
                REMOTE,
                fields.remote_type.map(|value| value.as_str()).unwrap_or(""),
                window,
                cx,
            ),
            currency: choices(
                CURRENCIES,
                CURRENCIES
                    .iter()
                    .find(|(code, _)| Some(*code) == fields.currency.as_deref())
                    .map(|(code, _)| *code)
                    .unwrap_or(""),
                window,
                cx,
            ),
            baseline: Vec::new(),
        };
        this.baseline = this.snapshot(cx);
        this
    }
    pub fn inputs(&self) -> [(&'static str, &'static str, &Entity<InputState>); 10] {
        [
            ("title", "Intitulé du poste", &self.title),
            ("offer_url", "URL de l’offre", &self.url),
            ("country", "Code pays ISO", &self.country),
            ("city", "Ville", &self.city),
            (
                "applied_date",
                "Date de candidature (JJ/MM/AAAA)",
                &self.applied,
            ),
            ("start_date", "Date de début (JJ/MM/AAAA)", &self.start),
            ("source", "Source", &self.source),
            ("salary_min", "Salaire annuel minimum", &self.minimum),
            ("salary_max", "Salaire annuel maximum", &self.maximum),
            ("interest", "Intérêt (1 à 5)", &self.interest),
        ]
    }
    pub fn snapshot(&self, cx: &App) -> Vec<String> {
        let mut values = self
            .inputs()
            .iter()
            .map(|(_, _, state)| state.read(cx).value().to_string())
            .collect::<Vec<_>>();
        values.extend([
            self.description.read(cx).value().to_string(),
            self.notes.read(cx).value().to_string(),
        ]);
        values.extend(
            [&self.status, &self.contract, &self.remote, &self.currency]
                .map(|state| Self::selected(state, cx).to_owned()),
        );
        values
    }
    pub fn changed(&self, cx: &App) -> bool {
        self.snapshot(cx) != self.baseline
    }
    fn selected(state: &Choices, cx: &App) -> &'static str {
        state.read(cx).selected_value().copied().unwrap_or("")
    }
    pub fn draft(
        &self,
        company: career_domain::EntityId,
        category: career_domain::EntityId,
        resume: Option<career_domain::EntityId>,
        cx: &App,
    ) -> Result<ApplicationDraft, ValidationError> {
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let date =
            |input: &Entity<InputState>, key| -> Result<Option<CivilDate>, ValidationError> {
                let value = text(input);
                if value.trim().is_empty() {
                    return Ok(None);
                }
                crate::applications::parse_french_date(&value)
                    .map(Some)
                    .ok_or_else(|| ValidationError::new(key, "Format de date JJ/MM/AAAA attendu"))
            };
        let optional = |input: &Entity<InputState>| {
            let value = text(input);
            (!value.trim().is_empty()).then_some(value)
        };
        let interest = text(&self.interest);
        let fields = ApplicationFields {
            offer_url: optional(&self.url),
            description: self.description.read(cx).value().to_string(),
            resume_version_id: resume,
            country: optional(&self.country),
            city: optional(&self.city),
            start_date: date(&self.start, "start_date")?,
            contract_type: Self::selected(&self.contract, cx).parse()?,
            source: optional(&self.source),
            salary_min: parse_salary(&text(&self.minimum))
                .map_err(|error| ValidationError::new("salary_min", error.message()))?,
            salary_max: parse_salary(&text(&self.maximum))
                .map_err(|error| ValidationError::new("salary_max", error.message()))?,
            currency: {
                let code = Self::selected(&self.currency, cx);
                (!code.is_empty()).then(|| code.to_owned())
            },
            remote_type: {
                let code = Self::selected(&self.remote, cx);
                if code.is_empty() {
                    None
                } else {
                    Some(code.parse()?)
                }
            },
            interest: if interest.trim().is_empty() {
                None
            } else {
                Some(
                    interest
                        .trim()
                        .parse()
                        .map_err(|_| ValidationError::new("interest", "Entier de 1 à 5 attendu"))?,
                )
            },
            notes: self.notes.read(cx).value().to_string(),
        };
        let status: ApplicationStatus = Self::selected(&self.status, cx).parse()?;
        ApplicationDraft::new(company, category, &text(&self.title))?
            .with_status(status, date(&self.applied, "applied_date")?)?
            .with_fields(fields)
    }
    pub fn select_fields(
        &self,
        disabled: bool,
        invalid: Option<&'static str>,
        error: Option<String>,
    ) -> Vec<Field> {
        [
            (&self.contract, "Type de contrat", "contract_type"),
            (&self.status, "Statut", "status"),
            (&self.remote, "Télétravail", "remote_type"),
            (&self.currency, "Devise du salaire", "currency"),
        ]
        .into_iter()
        .map(|(state, label, key)| {
            let mut field = Field::new().label(label).child(
                Select::new(state)
                    .accessibility_label(label)
                    .disabled(disabled),
            );
            if invalid == Some(key) {
                let error = error.clone().unwrap_or_default();
                field = field.description_fn(move |_, cx| {
                    div().text_color(cx.theme().danger).child(error.clone())
                });
            }
            field
        })
        .collect()
    }
    pub fn text_fields(
        &self,
        disabled: bool,
        invalid: Option<&'static str>,
        error: Option<String>,
        cx: &App,
    ) -> Vec<Field> {
        self.inputs()
            .into_iter()
            .map(|(key, label, state)| {
                let mut field = Field::new()
                    .label(label)
                    .required(
                        key == "title"
                            || (key == "applied_date"
                                && !matches!(
                                    Self::selected(&self.status, cx),
                                    "saved" | "withdrawn"
                                )),
                    )
                    .child(Input::new(state).disabled(disabled));
                if invalid == Some(key) || (invalid == Some("salary") && key.starts_with("salary_"))
                {
                    let error = error.clone().unwrap_or_default();
                    field = field.description_fn(move |_, cx| {
                        div().text_color(cx.theme().danger).child(error.clone())
                    });
                }
                field
            })
            .collect()
    }
    pub fn long_fields(&self, disabled: bool, span: u16) -> Vec<Field> {
        [
            (&self.description, "Description de l’offre"),
            (&self.notes, "Notes"),
        ]
        .into_iter()
        .map(|(state, label)| {
            Field::new()
                .label(label)
                .col_span(span)
                .child(Textarea::new(state).h_24().disabled(disabled))
        })
        .collect()
    }
}
