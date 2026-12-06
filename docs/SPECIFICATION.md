# Spécification fonctionnelle et technique

## Objectifs
CRM personnel de recherche d'emploi, Windows 11, hors ligne, données appartenant à l'utilisateur. Aucun serveur, compte, WebView ou télémétrie. UI française initiale, chaînes isolées pour anglais ultérieur. Nom provisoire Career Tracker.

## Navigation et UX
Fenêtre redimensionnable, barre latérale : Tableau de bord, Candidatures, Contacts, Entretiens, Rappels, CV, Templates, Statistiques, Paramètres. Tableau de bord : total, en attente, entretiens à venir, relances dues, candidatures récentes, bouton nouvelle candidature. Tableau avec recherche, filtres combinés (statut, catégorie, contrat, pays, entreprise, date), tri, pagination, actions de ligne et ouverture fiche. Kanban par statut avec glisser-déposer après MVP. Fiche candidature avec onglets Informations, Contacts, Historique, Entretiens, Rappels, Documents. Formulaires accessibles au clavier, validation inline, confirmation pour opérations destructives, état vide, erreurs récupérables, thème système/clair/sombre. Aucun mock dans le produit final.

## Candidatures
CRUD et archivage/restauration. Champs : intitulé obligatoire, entreprise obligatoire, URL de l'offre (http/https), description archivable, catégorie obligatoire personnalisable, version exacte du CV facultative, date candidature (obligatoire dès envoi), pays (code ISO), ville, date début, contrat, statut, notes, source, salaire min/max et devise optionnels, télétravail, intérêt 1–5. Dates d'entretien issues des événements. Détection doublons URL normalisée ou entreprise/poste, avec possibilité de poursuivre. Catégories initiales : Full Stack, Frontend, Backend, DevOps, Cloud, Cyber, Support N1/N2/N3, QA, DBA, Consultant IT. Contrats : CDI, CDD, VIE, stage, alternance, intérim, freelance, Try & Hire, autre. Statuts : saved, applied, waiting, interviewing, offer_received, accepted, rejected, withdrawn. Archivage indépendant du statut. Autoriser correction manuelle des statuts avec historique ; pas de transitions irréversibles artificielles. Chaque changement est transactionnel avec historique et recalcul des rappels automatiques.

## Entreprises et contacts
Entreprise : nom, site, site carrière, secteur, pays, notes ; liste candidatures et contacts associés. Contact : nom, prénom, entreprise, poste, téléphone (texte), e-mail, LinkedIn, rôle, notes, dernier échange calculé. N:M contacts/candidatures, un recruteur peut représenter plusieurs offres. CRUD, recherche, filtrage, détection doublon non bloquante. Suppression entreprise utilisée interdite ; archivage possible. Suppression contact avec confirmation et retrait associations ; préserver historique textuel pertinent.

## Entretiens et interactions
Plusieurs entretiens par candidature : type RH/technique/manager/test/autre, titre, instant, fuseau, lieu/lien, durée facultative, résultat, état planned/completed/cancelled, notes. Liste/calendrier, échéances et historique. Événements : candidature envoyée, réponse reçue, appel, mail, relance, note, entretien, changement de statut. Enregistrer une relance réellement envoyée manuellement ; copier un mail ne signifie pas envoyé. Le prochain entretien et dernière interaction sont dérivés.

## Rappels
Rappels manuels et automatiques modifiables : saved +2 jours ; applied sans réponse +7 jours ; relance sans réponse +7 jours (limite par défaut 2 relances) ; entretien -24 h et -1 h ; entretien terminé +1 jour et sans retour +7 jours ; offre avant date limite. Délais configurables, désactivation par règle, échéance locale choisie pour les délais en jours. Aucun envoi automatique. Réponse, changement de statut terminal, annulation/replanification entretien annulent/recalculent les rappels automatiques concernés ; préserver les rappels manuels sauf décision explicite. Actions : ouvrir candidature, terminer, reporter (1 h/demain/date), annuler. Scheduler unique, polling configurable ~30 s et vérification au démarrage/reprise ; les rappels manqués restent visibles, notifications groupées si nombreuses. État de livraison distinct de l'état métier ; identifiant de déduplication unique par règle/événement/échéance. Réserver les rappels à traiter transactionnellement, reprendre réservation expirée après crash, retry borné, accepter possible duplication de toast en cas de crash entre émission et persistance (pas de promesse exactly-once). Les rappels fonctionnent pendant que le processus tourne ; rattrapage après arrêt/veille, pas de garantie ordinateur éteint. Notification simple MVP ; boutons natifs riches si validés.

## CV et fichiers
Bibliothèque : nom, catégorie, langue, CV par défaut par catégorie, archive. Import PDF/DOCX/ODT, métadonnées, ouvrir avec application associée, export copie vers chemin choisi, ajouter version, liste des usages. Prévisualisation PDF intégrée optionnelle après MVP ; ouverture externe suffisante. Modification : exporter copie de travail, éditer puis importer nouvelle version ; ne jamais ouvrir la version historique en mode écriture sans copie. Version immuable, hash SHA-256, taille, chemin relatif, nom original, date. Empêcher suppression d'une version référencée. Contrôler extensions, tailles configurables et chemins ; ne pas exécuter de documents, nettoyer fichiers temporaires. Pièces jointes supplémentaires après MVP.

## Templates
CRUD, duplication, aperçu, choix langue et type, sujet, corps, variables autorisées : contact.first_name, contact.last_name, contact.email, company.name, application.title, application.applied_at, interview.date, user.full_name, user.signature. MiniJinja configuré strictement, uniquement substitution/formatage autorisé, sans accès externe ; validation des variables et limites de taille ; avertir pour données manquantes avant copie. Modèles FR par défaut : première/deuxième relance, remerciement, retour entretien, confirmation, spontanée, désistement, acceptation. Générer texte, copier sujet/corps séparément ou ouvrir mailto encodé (fallback copie si trop long). Jamais envoyer sans action utilisateur. Profil local nom/signature.

## Données et architecture
Workspace : domain (entités, règles), application (services, ports, DTO), infrastructure (SQLx, filesystem, Windows, scheduler, backup), desktop (GPUI, composition root, vues, état). Graphe : application -> domain ; infrastructure -> application/domain ; desktop -> application/infrastructure/domain. Runtime Tokio dédié, UI thread GPUI ; messages typés, résultat remis au contexte UI. Pas de SQL ou filesystem dans les callbacks UI.

### Schéma logique (à traduire en migrations SQLite)
UUID TEXT PK, timestamps UTC format uniforme, dates civiles ISO yyyy-mm-dd, contraintes CHECK et FK. Tous les objets modifiables ont created_at/updated_at. Noms uniques selon contexte, normalisation explicite ; les statuts et types fixes sont validés côté domaine et DB.

| Table | Colonnes clés (hors PK id sauf jointure) |
|---|---|
| companies | name, normalized_name, website, careers_url, sector, country, notes, archived_at |
| categories | name, color, archived_at |
| applications | company_id FK, category_id FK, resume_version_id FK nullable, title, offer_url, description, applied_date, country, city, start_date, contract_type, status, source, salary_min/max (unités mineures), currency, remote_type, interest, notes, archived_at |
| contacts | company_id FK nullable, first_name, last_name, job_title, phone, email, linkedin_url, role, notes, archived_at |
| application_contacts | application_id, contact_id, PK composite |
| application_events | application_id, contact_id nullable, type, occurred_at, notes |
| application_status_history | application_id, old_status nullable, new_status, changed_at |
| interviews | application_id, title, type, starts_at, timezone, duration_minutes, location, meeting_url, status, result, notes |
| reminders | application_id, interview_id nullable, rule_id nullable, origin, title, due_at, status, delivery_status, delivered_at, lease_until, attempt_count, dedup_key unique nullable, completed_at |
| reminder_rules | event_type, offset_value, offset_unit, enabled, config_json |
| resumes | name, category_id nullable, language, archived_at |
| resume_versions | resume_id, version_number, relative_path unique, original_name, sha256, size_bytes, created_at ; unique(resume_id,version_number) |
| category_default_resumes | category_id PK, resume_id FK |
| email_templates | name, language, type, subject, body |
| settings | key PK, value_json |
| attachments (post-MVP) | application_id, relative_path, original_name, sha256 |

Index applications(status, applied_date), company_id, category_id, resume_version_id ; reminders(status,due_at), interviews(starts_at), events(application_id,occurred_at), relations inverses. FK restrict sur versions utilisées ; cascades uniquement pour jointures/dépendances explicitement autorisées. Purge candidature avec confirmation et transaction ; archive par défaut. Migrations append-only ; tests depuis DB vide et version précédente.

## Stockage et sauvegarde
`%LOCALAPPDATA%/CareerTracker/{data, resumes, attachments, backups, logs, cache}` ; chemin résolu via API de dossier utilisateur. Mode `--data-dir` pour tests isolés, sans toucher réglages réels. SQLite WAL, transactions courtes. Sauvegarde quotidienne configurable (7 quotidiennes et 4 hebdomadaires par défaut), export ZIP contenant snapshot cohérent SQLite (online backup ou VACUUM INTO) + fichiers versionnés sous coordination des écritures, manifest version/hash. Écriture ZIP temporaire puis renommage. Restauration : vérification manifest/hash/intégrité SQLite, sécurité Zip Slip, compatibilité schéma, sauvegarde préalable, fermer connexions, swap avec rollback si échec. Export CSV UTF-8 avec échappement, neutraliser formules tableur. Pas de chiffrement applicatif MVP ; expliquer que fichiers et sauvegardes sont lisibles par utilisateur et recommander protection Windows/BitLocker ; pas de sync cloud implicite.

## Windows et distribution
Tray : ouvrir, nouvelle candidature, rappels, paramètres, quitter. Fermer fenêtre minimise au tray configurable ; quitter arrête le processus. Instance unique, IPC local validé. Auto-start opt-in HKCU Run, chemin installé quoté, argument --background. Notification native, gestion veille et rattrapage. Installateur Inno Setup par utilisateur sans admin si possible ; désinstaller en conservant données par défaut, proposer purge séparément ; version produit, icône, raccourci et identité toast. Signature de code non incluse par défaut (SmartScreen possible). Ne pas publier automatiquement.

## Statistiques
Total, envoyées, actives, réponses explicites (au moins un événement réponse), entretiens (au moins un entretien réalisé/planifié non annulé selon indicateur), offres, acceptations, relances dues. Taux de réponse = candidatures envoyées avec réponse / envoyées ; taux d'entretien = envoyées avec entretien non annulé / envoyées ; délai moyen première réponse après envoi, exclure dates incohérentes et absence de réponse. Zéro dénominateur = N/A. Ventilation semaine, catégorie, pays, contrat, source, version CV ; comparaison descriptive sans inférence causale. Filtres période basés sur date d'envoi.

## Hors MVP
Kanban avancé, aperçu PDF intégré, calendrier graphique avancé, statistiques détaillées, import CSV, FTS5, intégrations Gmail/Outlook et calendriers, extraction d'offres, LLM local, extension navigateur, synchronisation multi-appareils. Pas de scraping ni d'envoi automatique sans nouvelle spécification.
