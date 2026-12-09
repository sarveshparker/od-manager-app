//! Demo data used by the `seed` binary and by tests.
use sqlx::SqlitePool;

use crate::auth::password;
use crate::domain::Role;
use crate::repositories::{departments, students, users};

pub const ADMIN_EMAIL: &str = "admin@college.test";
pub const ADMIN_PASSWORD: &str = "Admin@123";
pub const STAFF_PASSWORD: &str = "Staff@123";
pub const STUDENT_PASSWORD: &str = "Student@123";

/// Creates the demo data. Returns false if data already exists.
pub async fn run(pool: &SqlitePool) -> Result<bool, Box<dyn std::error::Error>> {
    if users::find_by_email(pool, ADMIN_EMAIL).await?.is_some() {
        return Ok(false);
    }
    let admin_hash = password::hash(ADMIN_PASSWORD)?;
    let staff_hash = password::hash(STAFF_PASSWORD)?;
    let student_hash = password::hash(STUDENT_PASSWORD)?;

    users::create(
        pool,
        "Admin User",
        ADMIN_EMAIL,
        &admin_hash,
        Role::Admin,
        None,
    )
    .await?;

    let cse = departments::create(pool, "Computer Science", None).await?;
    let ece = departments::create(pool, "Electronics", None).await?;

    let hod_cse = users::create(
        pool,
        "Dr. Hari (HOD CSE)",
        "hod.cse@college.test",
        &staff_hash,
        Role::Hod,
        Some(cse),
    )
    .await?;
    let hod_ece = users::create(
        pool,
        "Dr. Esha (HOD ECE)",
        "hod.ece@college.test",
        &staff_hash,
        Role::Hod,
        Some(ece),
    )
    .await?;
    departments::set_hod(pool, cse, Some(hod_cse)).await?;
    departments::set_hod(pool, ece, Some(hod_ece)).await?;

    let adv_cse = users::create(
        pool,
        "Prof. Anand (Advisor CSE)",
        "advisor.cse@college.test",
        &staff_hash,
        Role::Advisor,
        Some(cse),
    )
    .await?;
    let adv_ece = users::create(
        pool,
        "Prof. Bela (Advisor ECE)",
        "advisor.ece@college.test",
        &staff_hash,
        Role::Advisor,
        Some(ece),
    )
    .await?;

    for i in 1..=10 {
        let (dept, advisor, prefix, tag) = if i <= 5 {
            (cse, adv_cse, "CSE", "cse")
        } else {
            (ece, adv_ece, "ECE", "ece")
        };
        let n = if i <= 5 { i } else { i - 5 };
        let name = format!("Student {prefix} {n}");
        let email = format!("student{i}@college.test");
        let roll = format!("21{prefix}{n:03}");
        let _ = tag;
        students::create_with_user(
            pool,
            &students::NewStudent {
                name: &name,
                email: &email,
                password_hash: &student_hash,
                roll_no: &roll,
                department_id: dept,
                year: 3,
                section: "A",
                advisor_user_id: Some(advisor),
                ..Default::default()
            },
        )
        .await?;
    }
    Ok(true)
}
