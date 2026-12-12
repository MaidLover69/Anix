//! The TypeScript helper is this program under whatever name it has: `main` says so, and the
//! helper lookup then takes the running executable (a test binary is not called `anix`).

#[test]
fn the_helper_is_the_running_program_once_main_says_it_answers_the_helper_argument() {
    anix_lib::plugins::transpile::this_program_answers();
    assert_eq!(anix_lib::plugins::transpile::helper_exe().unwrap(), std::env::current_exe().unwrap());
}
