##! Test support: sends one word to the control socket of the running client
##! of an interface, as `ifup` and `ifdown` do. Arguments: word, interface.
use lib.dhcp_live as live

proc main(...argv: List[Str]) [fs, process, net, env, error] {
  live.ask(live.settings_from_environment(argv[1])?, argv[0])
}
