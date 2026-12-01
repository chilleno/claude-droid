import AVFoundation
import AppKit
import Carbon.HIToolbox
import CoreAudio
import FluidAudio
import Foundation

// MARK: system sound

/// Mute and unmute the Mac's sound output (the default output device).
enum SystemSound {
    /// What we silenced, and how to undo it; nil when we did not touch anything.
    static var muted: (device: AudioDeviceID, volume: Float32?)?

    static func defaultOutput() -> AudioDeviceID? {
        var device = AudioDeviceID(0)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultOutputDevice,
                                                 mScope: kAudioObjectPropertyScopeGlobal,
                                                 mElement: kAudioObjectPropertyElementMain)
        let status = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device)
        return status == noErr && device != 0 ? device : nil
    }

    private static func address(_ selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioDevicePropertyScopeOutput,
                                   mElement: kAudioObjectPropertyElementMain)
    }

    private static func get<T>(_ device: AudioDeviceID, _ selector: AudioObjectPropertySelector, _ value: inout T) -> Bool {
        var address = address(selector)
        var size = UInt32(MemoryLayout<T>.size)
        return AudioObjectHasProperty(device, &address)
            && AudioObjectGetPropertyData(device, &address, 0, nil, &size, &value) == noErr
    }

    private static func set<T>(_ device: AudioDeviceID, _ selector: AudioObjectPropertySelector, _ value: T) -> Bool {
        var address = address(selector)
        var settable = DarwinBoolean(false)
        guard AudioObjectHasProperty(device, &address),
              AudioObjectIsPropertySettable(device, &address, &settable) == noErr, settable.boolValue else { return false }
        var copy = value
        return AudioObjectSetPropertyData(device, &address, 0, nil, UInt32(MemoryLayout<T>.size), &copy) == noErr
    }

    /// Silence the output. Returns a word for the log.
    static func mute() -> String {
        guard muted == nil, let device = defaultOutput() else { return "" }
        var already = UInt32(0)
        if get(device, kAudioDevicePropertyMute, &already), already != 0 { return "already muted" }
        if set(device, kAudioDevicePropertyMute, UInt32(1)) {
            muted = (device, nil)
            return "muted"
        }
        // Devices without a mute switch: turn the volume down instead.
        var volume = Float32(0)
        if get(device, kAudioHardwareServiceDeviceProperty_VirtualMainVolume, &volume), volume > 0,
           set(device, kAudioHardwareServiceDeviceProperty_VirtualMainVolume, Float32(0)) {
            muted = (device, volume)
            return "volume down"
        }
        return "cannot mute this output device"
    }

    /// Undo `mute()`. Safe to call when nothing was muted.
    static func restore() {
        guard let (device, volume) = muted else { return }
        muted = nil
        if let volume {
            _ = set(device, kAudioHardwareServiceDeviceProperty_VirtualMainVolume, volume)
        } else {
            _ = set(device, kAudioDevicePropertyMute, UInt32(0))
        }
    }
}
