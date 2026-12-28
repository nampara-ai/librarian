import AppKit
import Darwin

signal(SIGPIPE, SIG_IGN)
let application = NSApplication.shared
let studio = MainActor.assumeIsolated { StudioApp() }
application.setActivationPolicy(.regular)
application.delegate = studio
application.run()
