import AppCore
import Foundation

// MARK: the camera: the Mac's live view, following, one photo
//
// One camera, one user at a time: the view's own camera, the person finder while the droid
// follows, or a photo the Mac asked for.

extension Eyes {
    func wireSight() {
        // Stopped here: the Mac is told, so that it asks no more.
        model.onStopWatching = { [unowned self] in
            guard model.watched else { return }
            model.watched = false
            link.unwatch()
            applyWatching()
        }
        viewCamera.onView = { [weak self] picture in
            guard let self, self.model.watched, !self.model.following else { return }
            self.link.view(picture: picture, person: [])
        }
        finder.onTarget = { [weak self] bearing, distance, sure in self?.link.target(bearing: bearing, distance: distance, sure: sure) }
        finder.onPose = { [weak self] x, y, heading, tilt in self?.link.pose(x: x, y: y, heading: heading, tilt: tilt) }
        finder.onView = { [weak self] picture, person in
            guard let self, self.model.watched else { return }
            self.link.view(picture: picture, person: person)
        }
    }

    func setFollowing(_ on: Bool) {
        let can = on && model.cameraOn && platform.front()
        model.following = can
        listening.watchForStop = can
        // One camera, one user at a time: the view's own camera lets go before the finder
        // takes it, and takes it back after.
        if can { applyWatching() }
        if can, findsPeople { finder.start() } else { finder.stop() }
        if !can { applyWatching() }
    }

    /// Who sends the pictures while the Mac watches: the person finder while following
    /// (it has the camera then), the view's own camera otherwise. Nobody while a photo is
    /// taken, the camera is off, or the app is not in front.
    func applyWatching() {
        let can = model.watched && model.cameraOn && platform.front()
        finder.watched = can && model.following
        if can, !model.following, !model.looking { viewCamera.start() } else { viewCamera.stop() }
    }

    /// One photo, because the Mac asked. The screen says so before and while it is taken.
    func look(id: String, which: String) {
        guard model.cameraOn else { link.done(id: id, problem: "The camera is switched off on the device."); return }
        guard platform.front() else { link.done(id: id, problem: "The device's app is not in front: its camera cannot be used."); return }
        model.looking = true
        // The photo needs the camera to itself.
        applyWatching()
        camera.take(which) { [weak self] picture, problem in
            DispatchQueue.main.async {
                guard let self else { return }
                // The sign stays a moment longer than the photo takes: long enough to be seen.
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { self.model.looking = false; self.applyWatching() }
                if let picture { self.link.photo(id: id, picture: picture) }
                else { self.link.done(id: id, problem: problem ?? "The photo could not be taken.") }
            }
        }
    }
}
