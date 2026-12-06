use gpui_kit::assets::IconName;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Route {
    #[default]
    Dashboard,
    Applications,
    Contacts,
    Interviews,
    Reminders,
    Resumes,
    Templates,
    Statistics,
    Settings,
}
impl Route {
    pub const ALL: [Self; 9] = [
        Self::Dashboard,
        Self::Applications,
        Self::Contacts,
        Self::Interviews,
        Self::Reminders,
        Self::Resumes,
        Self::Templates,
        Self::Statistics,
        Self::Settings,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard",
            Self::Applications => "applications",
            Self::Contacts => "contacts",
            Self::Interviews => "interviews",
            Self::Reminders => "reminders",
            Self::Resumes => "resumes",
            Self::Templates => "templates",
            Self::Statistics => "statistics",
            Self::Settings => "settings",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Tableau de bord",
            Self::Applications => "Candidatures",
            Self::Contacts => "Contacts",
            Self::Interviews => "Entretiens",
            Self::Reminders => "Rappels",
            Self::Resumes => "Mes CV",
            Self::Templates => "Templates de mail",
            Self::Statistics => "Statistiques",
            Self::Settings => "Paramètres",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Dashboard => "Vue d’ensemble de votre recherche d’emploi",
            Self::Applications => "Retrouvez les offres et candidatures que vous suivez",
            Self::Contacts => "Répertoire des recruteurs et interlocuteurs",
            Self::Interviews => "Vos entretiens et prochaines échéances",
            Self::Reminders => "Retrouvez les suivis à effectuer",
            Self::Resumes => "Bibliothèque locale et versions envoyées",
            Self::Templates => "Vos modèles de correspondance",
            Self::Statistics => "Analyse des candidatures et des réponses",
            Self::Settings => "Personnaliser Career Tracker",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Self::Dashboard => IconName::LayoutDashboard,
            Self::Applications => IconName::BriefcaseBusiness,
            Self::Contacts => IconName::Users,
            Self::Interviews => IconName::CalendarDays,
            Self::Reminders => IconName::Bell,
            Self::Resumes => IconName::FileText,
            Self::Templates => IconName::Mail,
            Self::Statistics => IconName::ChartColumn,
            Self::Settings => IconName::Settings,
        }
    }
    pub fn next(self, reverse: bool) -> Self {
        let ix = Self::ALL
            .iter()
            .position(|route| *route == self)
            .unwrap_or_default();
        Self::ALL[(ix + if reverse { Self::ALL.len() - 1 } else { 1 }) % Self::ALL.len()]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_order_wraps_and_ids_are_stable() {
        let mut route = Route::Dashboard;
        let mut ids = std::collections::HashSet::new();
        for expected in Route::ALL {
            assert_eq!(route, expected);
            assert!(ids.insert(route.id()));
            route = route.next(false);
        }
        assert_eq!(route, Route::Dashboard);
        assert_eq!(route.next(true), Route::Settings);
    }
}
