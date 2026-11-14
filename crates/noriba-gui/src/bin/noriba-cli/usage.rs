//! The `--help` text.

pub(crate) const USAGE: &str = r#"noriba-cli: CLI interface for noriba terminal and tools

USAGE:
  File viewer:
    noriba-cli view open <file>[:<line>[-<line>]]
                                      show a Markdown, PDF or source <file> in this terminal's
                                      viewer (a quote copied from the viewer works as is)
    noriba-cli view open <file> p.<n> show a PDF at page <n>
    noriba-cli view open <URL>        show a web page (an http:// or https:// address) in
                                      this terminal's browser; no page or line can follow it
    noriba-cli view goto <line>[-<line>] | p.<n>
                                      move the viewer to a line, a line range or a PDF page
    noriba-cli view find <text>... [--list | --nth <n>]
                                      search the document and jump to the first (or n-th) match
    noriba-cli view find --next | --prev
                                      jump to the next / previous match of the last find
    noriba-cli view outline           list the headings (Markdown) or bookmarks (PDF)
    noriba-cli view status [--web | --file]
                                      which file (line / page) or web page is on screen
    noriba-cli view close [--web | --file]
                                      close this terminal's viewer or browser; without a
                                      flag, the one in front
    noriba-cli open <file> | <URL>    (shortcut for view open)
    noriba-cli close                  (shortcut for view close)

  Terminal management:
    noriba-cli terminal open [--shell <SHELL>] [--cwd <PATH>] [--close-on-exit]
                             [--role <ROLE>] [--desc <TEXT>] [--auto-enter]
                             [--raw] [--no-screen] [--background|-b|--bg]
                             [-- <command>...]
                                      open a new terminal tab in this project and print
                                      its ID; if --role is given, joins messaging
                                      bus synchronously upon creation
    noriba-cli terminal close <ID>    close a terminal tab by ID or prefix
    noriba-cli term open ...          (shortcut for terminal open)
    noriba-cli term close ...         (shortcut for terminal close)

  Cross-machine terminal messaging:
    noriba-cli msg join --role <ROLE> [--desc <TEXT>] [--auto-enter] [--raw] [--no-screen]
                                      join terminal messaging bus; a delivered
                                      message is pasted after a line naming its
                                      sender ("[noriba msg from <role>@<host> <id>]"),
                                      --raw pastes the message text as is (for a
                                      plain shell that runs delivered commands);
                                      only a joined terminal receives messages, so
                                      join before expecting a reply;
                                      --no-screen   keep this terminal's screen private (state only)
    noriba-cli msg leave              leave terminal messaging bus
    noriba-cli msg status             display current terminal bus status
    noriba-cli msg list [--role <ROLE>]
                                      discover reachable terminals on LAN
    noriba-cli msg send (<ID> | --role <ROLE> | --all) [<MSG>] [--wait <SECS>] [--no-enter]
                                      send <MSG> to the target terminal(s); without
                                      <MSG> the message is read from stdin (one
                                      trailing newline is dropped); --all waits the
                                      whole discovery window (1-3 s) before delivering

  A flag takes its value as the next word or as --flag=value; `--` ends the
  flags so a message may start with `-`.

  General:
    noriba-cli --help | -h            show this help message
    noriba-cli --version              show version
"#;
