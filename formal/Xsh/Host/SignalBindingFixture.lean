namespace Xsh.Host.SignalShutdown

/-- Shared exact lexical-binding rows. The native direct/frames publication
test reads the unique raw literal below; the signal contract checks its value. -/
def bindingFixture : String := r#"hook before 40
hook after 1000
defer live 50
"#

end Xsh.Host.SignalShutdown
