-- Product schema. Separate from the immutable phase 0 migration history.
-- UTC instants are fixed-width RFC3339 milliseconds; civil dates never have a timezone.

CREATE TABLE companies (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), name TEXT NOT NULL CHECK(length(trim(name)) BETWEEN 1 AND 200), normalized_name TEXT NOT NULL CHECK(length(normalized_name) > 0),
    website TEXT, careers_url TEXT, sector TEXT, country TEXT CHECK(country IS NULL OR (length(country)=2 AND country NOT GLOB '*[^A-Z]*')), notes TEXT NOT NULL DEFAULT '',
    archived_at TEXT CHECK(archived_at IS NULL OR (length(archived_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', archived_at, '+0 seconds') IS archived_at AND substr(archived_at,1,4) BETWEEN '0001' AND '9999')), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE categories (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), name TEXT NOT NULL CHECK(length(trim(name)) BETWEEN 1 AND 100), normalized_name TEXT NOT NULL UNIQUE,
    color TEXT NOT NULL CHECK(length(color)=7 AND substr(color,1,1)='#' AND substr(color,2) NOT GLOB '*[^0-9a-fA-F]*'),
    archived_at TEXT CHECK(archived_at IS NULL OR (length(archived_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', archived_at, '+0 seconds') IS archived_at AND substr(archived_at,1,4) BETWEEN '0001' AND '9999')), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE contacts (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), company_id TEXT REFERENCES companies(id) ON DELETE RESTRICT,
    first_name TEXT NOT NULL DEFAULT '', last_name TEXT NOT NULL DEFAULT '', job_title TEXT, phone TEXT, email TEXT, linkedin_url TEXT, role TEXT, notes TEXT NOT NULL DEFAULT '',
    archived_at TEXT CHECK(archived_at IS NULL OR (length(archived_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', archived_at, '+0 seconds') IS archived_at AND substr(archived_at,1,4) BETWEEN '0001' AND '9999')), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999')),
    CHECK(length(trim(first_name)) + length(trim(last_name)) > 0)
) STRICT;

CREATE TABLE resumes (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), name TEXT NOT NULL CHECK(length(trim(name)) > 0), category_id TEXT REFERENCES categories(id) ON DELETE RESTRICT,
    language TEXT NOT NULL CHECK(length(language) BETWEEN 2 AND 16), archived_at TEXT CHECK(archived_at IS NULL OR (length(archived_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', archived_at, '+0 seconds') IS archived_at AND substr(archived_at,1,4) BETWEEN '0001' AND '9999')), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE resume_versions (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), resume_id TEXT NOT NULL REFERENCES resumes(id) ON DELETE RESTRICT,
    version_number INTEGER NOT NULL CHECK(version_number > 0),
    relative_path TEXT NOT NULL UNIQUE CHECK(relative_path GLOB 'resumes/*' AND instr(relative_path,'..')=0 AND instr(relative_path,char(92))=0 AND instr(relative_path,':')=0 AND instr(relative_path,'//')=0),
    original_name TEXT NOT NULL CHECK(length(original_name)>0),
    sha256 TEXT NOT NULL CHECK(length(sha256)=64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    size_bytes INTEGER NOT NULL CHECK(size_bytes > 0), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')), UNIQUE(resume_id,version_number)
) STRICT;

CREATE TABLE category_default_resumes (
    category_id TEXT PRIMARY KEY NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    resume_id TEXT NOT NULL REFERENCES resumes(id) ON DELETE RESTRICT, created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE applications (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), company_id TEXT NOT NULL REFERENCES companies(id) ON DELETE RESTRICT,
    category_id TEXT NOT NULL REFERENCES categories(id) ON DELETE RESTRICT,
    resume_version_id TEXT REFERENCES resume_versions(id) ON DELETE RESTRICT,
    title TEXT NOT NULL CHECK(length(trim(title)) BETWEEN 1 AND 200), offer_url TEXT CHECK(offer_url IS NULL OR offer_url GLOB 'https://?*' OR offer_url GLOB 'http://?*'),
    description TEXT NOT NULL DEFAULT '', applied_date TEXT CHECK(applied_date IS NULL OR (length(applied_date) = 10 AND date(applied_date, '+0 days') IS applied_date AND substr(applied_date,1,4) BETWEEN '0001' AND '9999')), country TEXT CHECK(country IS NULL OR (length(country)=2 AND country NOT GLOB '*[^A-Z]*')),
    city TEXT, start_date TEXT CHECK(start_date IS NULL OR (length(start_date) = 10 AND date(start_date, '+0 days') IS start_date AND substr(start_date,1,4) BETWEEN '0001' AND '9999')),
    contract_type TEXT NOT NULL DEFAULT 'other' CHECK(contract_type IN ('permanent','fixed_term','vie','internship','apprenticeship','temporary','freelance','try_and_hire','other')),
    status TEXT NOT NULL DEFAULT 'saved' CHECK(status IN ('saved','applied','waiting','interviewing','offer_received','accepted','rejected','withdrawn')),
    source TEXT, salary_min INTEGER CHECK(salary_min IS NULL OR salary_min >= 0), salary_max INTEGER CHECK(salary_max IS NULL OR salary_max >= 0),
    currency TEXT CHECK(currency IS NULL OR (length(currency)=3 AND currency NOT GLOB '*[^A-Z]*')),
    remote_type TEXT CHECK(remote_type IS NULL OR remote_type IN ('onsite','hybrid','remote')),
    interest INTEGER CHECK(interest BETWEEN 1 AND 5), notes TEXT NOT NULL DEFAULT '', archived_at TEXT CHECK(archived_at IS NULL OR (length(archived_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', archived_at, '+0 seconds') IS archived_at AND substr(archived_at,1,4) BETWEEN '0001' AND '9999')), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999')),
    CHECK(status IN ('saved','withdrawn') OR applied_date IS NOT NULL),
    CHECK(salary_min IS NULL OR salary_max IS NULL OR salary_min <= salary_max),
    CHECK((salary_min IS NULL AND salary_max IS NULL) OR currency IS NOT NULL)
) STRICT;

CREATE TABLE application_contacts (
    application_id TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    contact_id TEXT NOT NULL REFERENCES contacts(id) ON DELETE CASCADE, PRIMARY KEY(application_id,contact_id)
) STRICT;

CREATE TABLE application_events (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), application_id TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    contact_id TEXT REFERENCES contacts(id) ON DELETE SET NULL,
    type TEXT NOT NULL CHECK(type IN ('applied','response','call','email','follow_up','note','interview','status_change')),
    occurred_at TEXT NOT NULL CHECK((length(occurred_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', occurred_at, '+0 seconds') IS occurred_at AND substr(occurred_at,1,4) BETWEEN '0001' AND '9999')), notes TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE application_status_history (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), application_id TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    old_status TEXT CHECK(old_status IS NULL OR old_status IN ('saved','applied','waiting','interviewing','offer_received','accepted','rejected','withdrawn')),
    new_status TEXT NOT NULL CHECK(new_status IN ('saved','applied','waiting','interviewing','offer_received','accepted','rejected','withdrawn')),
    changed_at TEXT NOT NULL CHECK((length(changed_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '+0 seconds') IS changed_at AND substr(changed_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE interviews (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), application_id TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    title TEXT NOT NULL CHECK(length(trim(title)) > 0),
    type TEXT NOT NULL CHECK(type IN ('hr','technical','manager','test','other')),
    starts_at TEXT NOT NULL CHECK((length(starts_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', starts_at, '+0 seconds') IS starts_at AND substr(starts_at,1,4) BETWEEN '0001' AND '9999')), timezone TEXT NOT NULL CHECK(length(trim(timezone)) > 0),
    duration_minutes INTEGER CHECK(duration_minutes > 0), location TEXT, meeting_url TEXT,
    status TEXT NOT NULL CHECK(status IN ('planned','completed','cancelled')), result TEXT, notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999')), UNIQUE(id,application_id)
) STRICT;

CREATE TABLE reminder_rules (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), event_type TEXT NOT NULL UNIQUE CHECK(event_type IN ('saved','applied','follow_up','interview_before_24h','interview_before_1h','interview_completed','interview_no_response','offer_deadline')),
    offset_value INTEGER NOT NULL, offset_unit TEXT NOT NULL CHECK(offset_unit IN ('days','hours')),
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)), config_json TEXT NOT NULL CHECK(json_valid(config_json)),
    created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE reminders (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), application_id TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    interview_id TEXT, rule_id TEXT REFERENCES reminder_rules(id) ON DELETE RESTRICT,
    origin TEXT NOT NULL CHECK(origin IN ('manual','automatic')), title TEXT NOT NULL CHECK(length(trim(title))>0),
    due_at TEXT NOT NULL CHECK((length(due_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', due_at, '+0 seconds') IS due_at AND substr(due_at,1,4) BETWEEN '0001' AND '9999')), status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','completed','cancelled')),
    delivery_status TEXT NOT NULL DEFAULT 'pending' CHECK(delivery_status IN ('pending','in_flight','delivered','failed')),
    delivered_at TEXT CHECK(delivered_at IS NULL OR (length(delivered_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', delivered_at, '+0 seconds') IS delivered_at AND substr(delivered_at,1,4) BETWEEN '0001' AND '9999')), lease_until TEXT CHECK(lease_until IS NULL OR (length(lease_until) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', lease_until, '+0 seconds') IS lease_until AND substr(lease_until,1,4) BETWEEN '0001' AND '9999')), attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count>=0),
    dedup_key TEXT UNIQUE CHECK(dedup_key IS NULL OR length(dedup_key)>0), completed_at TEXT CHECK(completed_at IS NULL OR (length(completed_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', completed_at, '+0 seconds') IS completed_at AND substr(completed_at,1,4) BETWEEN '0001' AND '9999')), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999')),
    FOREIGN KEY(interview_id,application_id) REFERENCES interviews(id,application_id) ON DELETE CASCADE,
    CHECK((origin='manual' AND rule_id IS NULL) OR (origin='automatic' AND rule_id IS NOT NULL AND dedup_key IS NOT NULL)),
    CHECK((delivery_status='in_flight') = (lease_until IS NOT NULL)),
    CHECK((delivery_status='delivered') = (delivered_at IS NOT NULL)),
    CHECK((status='completed') = (completed_at IS NOT NULL))
) STRICT;

CREATE TABLE email_templates (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*' AND id <> '00000000-0000-0000-0000-000000000000'), name TEXT NOT NULL CHECK(length(trim(name))>0), language TEXT NOT NULL CHECK(length(language) BETWEEN 2 AND 16),
    type TEXT NOT NULL CHECK(type IN ('first_follow_up','second_follow_up','thank_you','interview_feedback','confirmation','spontaneous','withdrawal','acceptance','custom')),
    subject TEXT NOT NULL, body TEXT NOT NULL, created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE TABLE settings (
    key TEXT PRIMARY KEY NOT NULL CHECK(length(key)>0), value_json TEXT NOT NULL CHECK(json_valid(value_json)), created_at TEXT NOT NULL CHECK((length(created_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+0 seconds') IS created_at AND substr(created_at,1,4) BETWEEN '0001' AND '9999')),
    updated_at TEXT NOT NULL CHECK((length(updated_at) = 24 AND strftime('%Y-%m-%dT%H:%M:%fZ', updated_at, '+0 seconds') IS updated_at AND substr(updated_at,1,4) BETWEEN '0001' AND '9999'))
) STRICT;

CREATE INDEX companies_name ON companies(normalized_name);
CREATE INDEX applications_status_date ON applications(status, applied_date);
CREATE INDEX applications_company ON applications(company_id);
CREATE INDEX applications_category ON applications(category_id);
CREATE INDEX applications_resume_version ON applications(resume_version_id);
CREATE INDEX contacts_company ON contacts(company_id);
CREATE INDEX contacts_applications ON application_contacts(contact_id, application_id);
CREATE INDEX events_application_time ON application_events(application_id, occurred_at);
CREATE INDEX events_contact ON application_events(contact_id);
CREATE INDEX status_history_application_time ON application_status_history(application_id, changed_at);
CREATE INDEX interviews_start ON interviews(starts_at);
CREATE INDEX interviews_application ON interviews(application_id);
CREATE INDEX reminders_due ON reminders(status, due_at);
CREATE INDEX reminders_application ON reminders(application_id);
CREATE INDEX reminders_interview ON reminders(interview_id, application_id);
CREATE INDEX reminders_rule ON reminders(rule_id);
CREATE INDEX resumes_category ON resumes(category_id);
CREATE INDEX category_defaults_resume ON category_default_resumes(resume_id);

CREATE TRIGGER resume_versions_immutable BEFORE UPDATE ON resume_versions BEGIN
    SELECT RAISE(ABORT, 'Resume versions are immutable');
END;
CREATE TRIGGER status_history_immutable BEFORE UPDATE ON application_status_history BEGIN
    SELECT RAISE(ABORT, 'Status history is immutable');
END;
