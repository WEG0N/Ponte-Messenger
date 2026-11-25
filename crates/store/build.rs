// Recompila quando uma migração muda: `embed_migrations!` embute as migrações no binário.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
