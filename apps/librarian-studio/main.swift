import AppKit
import Darwin

signal(SIGPIPE, SIG_IGN)
let application = NSApplication.shared
let studio = StudioApp()
application.setActivationPolicy(.regular)
application.delegate = studio
application.run()
