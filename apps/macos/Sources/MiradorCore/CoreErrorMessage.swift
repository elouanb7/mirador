import Foundation

// Written by hand, next to the generated bindings: UniFFI keeps `CoreError` internal to this
// module, so its sentence is read here.

/// The French sentence carried by an error from the core, ready to show.
public func coreErrorMessage(_ error: Error) -> String {
    if let error = error as? CoreError, case let .Failed(message) = error {
        return message
    }
    return error.localizedDescription
}
