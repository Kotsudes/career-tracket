use super::{
    Database,
    repository::{failure, field, parse},
};
use career_application::{Catalog, CatalogAdministration, Category, Company, RepositoryError};
use career_domain::{EntityId, Name, UtcInstant, normalize_name};
use sqlx::sqlite::SqliteRow;

pub(super) fn read_company(row: SqliteRow) -> Result<Company, RepositoryError> {
    let mut company = Company::new(
        parse(field(&row, "id")?)?,
        Name::new(field::<&str>(&row, "name")?).map_err(RepositoryError::InvalidData)?,
        parse(field(&row, "created_at")?)?,
    );
    company.updated_at = parse(field(&row, "updated_at")?)?;
    company.website = field(&row, "website")?;
    company.careers_url = field(&row, "careers_url")?;
    company.sector = field(&row, "sector")?;
    company.country = field(&row, "country")?;
    company.notes = field(&row, "notes")?;
    company.archived_at = field::<Option<String>>(&row, "archived_at")?
        .map(parse)
        .transpose()?;
    Ok(company)
}
pub(super) fn read_category(row: SqliteRow) -> Result<Category, RepositoryError> {
    let mut category = Category::new(
        parse(field(&row, "id")?)?,
        field(&row, "name")?,
        field(&row, "color")?,
    );
    category.archived_at = field::<Option<String>>(&row, "archived_at")?
        .map(parse)
        .transpose()?;
    Ok(category)
}
fn changed(rows: u64) -> Result<(), RepositoryError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(RepositoryError::NotFound)
    }
}
impl CatalogAdministration for Database {
    async fn catalog(&self) -> Result<Catalog, RepositoryError> {
        let mut catalog = Catalog::default();
        catalog.companies = sqlx::query("SELECT * FROM companies ORDER BY normalized_name,id")
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(read_company)
            .collect::<Result<_, _>>()?;
        catalog.categories = sqlx::query("SELECT * FROM categories ORDER BY normalized_name,id")
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(read_category)
            .collect::<Result<_, _>>()?;
        Ok(catalog)
    }
    async fn company(&self, id: EntityId) -> Result<Option<Company>, RepositoryError> {
        sqlx::query("SELECT * FROM companies WHERE id=?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?
            .map(read_company)
            .transpose()
    }
    async fn category(&self, id: EntityId) -> Result<Option<Category>, RepositoryError> {
        sqlx::query("SELECT * FROM categories WHERE id=?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?
            .map(read_category)
            .transpose()
    }
    async fn update_company(&self, company: &Company) -> Result<(), RepositoryError> {
        let result=sqlx::query("UPDATE companies SET name=?,normalized_name=?,website=?,careers_url=?,sector=?,country=?,notes=?,updated_at=? WHERE id=?")
            .bind(company.name.as_str()).bind(company.name.normalized()).bind(&company.website).bind(&company.careers_url)
            .bind(&company.sector).bind(&company.country).bind(&company.notes).bind(company.updated_at.to_string()).bind(company.id.to_string())
            .execute(&self.pool).await.map_err(failure)?;
        changed(result.rows_affected())
    }
    async fn delete_company(&self, id: EntityId) -> Result<(), RepositoryError> {
        changed(
            sqlx::query("DELETE FROM companies WHERE id=?")
                .bind(id.to_string())
                .execute(&self.pool)
                .await
                .map_err(failure)?
                .rows_affected(),
        )
    }
    async fn archive_company(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        changed(
            sqlx::query("UPDATE companies SET archived_at=?,updated_at=? WHERE id=?")
                .bind(archived.then(|| at.to_string()))
                .bind(at.to_string())
                .bind(id.to_string())
                .execute(&self.pool)
                .await
                .map_err(failure)?
                .rows_affected(),
        )
    }
    async fn save_category(
        &self,
        category: &Category,
        at: UtcInstant,
        is_new: bool,
    ) -> Result<(), RepositoryError> {
        let result=if is_new {
            sqlx::query("INSERT INTO categories(id,name,normalized_name,color,created_at,updated_at) VALUES(?,?,?,?,?,?)")
                .bind(category.id.to_string()).bind(&category.name).bind(normalize_name(&category.name)).bind(&category.color).bind(at.to_string()).bind(at.to_string()).execute(&self.pool).await
        }else{
            sqlx::query("UPDATE categories SET name=?,normalized_name=?,color=?,updated_at=? WHERE id=?")
                .bind(&category.name).bind(normalize_name(&category.name)).bind(&category.color).bind(at.to_string()).bind(category.id.to_string()).execute(&self.pool).await
        }.map_err(failure)?;
        changed(result.rows_affected())
    }
    async fn delete_category(&self, id: EntityId) -> Result<(), RepositoryError> {
        changed(
            sqlx::query("DELETE FROM categories WHERE id=?")
                .bind(id.to_string())
                .execute(&self.pool)
                .await
                .map_err(failure)?
                .rows_affected(),
        )
    }
    async fn archive_category(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        changed(
            sqlx::query("UPDATE categories SET archived_at=?,updated_at=? WHERE id=?")
                .bind(archived.then(|| at.to_string()))
                .bind(at.to_string())
                .bind(id.to_string())
                .execute(&self.pool)
                .await
                .map_err(failure)?
                .rows_affected(),
        )
    }
}
