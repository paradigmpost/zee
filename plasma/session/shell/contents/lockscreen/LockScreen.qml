// zee's lock screen (plans/0001 §2). kscreenlocker's greeter loads this file
// from the Plasma shell package named by PLASMA_DEFAULT_SHELL, which
// zee-session sets. The greeter provides globals (context properties):
// authenticator, kscreenlocker_userName, kscreenlocker_userImage, wallpaper and
// config. This file only passes them on, so LockScreenUi.qml can be previewed
// with stand-ins (tests/lockscreen/preview).
import QtQuick

Item {
    id: root

    // Written by the greeter.
    property bool viewVisible: false
    property bool locked: false
    property string notification
    signal clearPassword()
    signal notificationRepeated()

    // The greeter's globals, read here: inside LockScreenUi the same names
    // would resolve to its own properties (a binding to itself).
    readonly property var greeterAuthenticator: authenticator
    readonly property string greeterUserName: kscreenlocker_userName
    readonly property Item greeterWallpaper: typeof wallpaper === "undefined" ? null : wallpaper

    implicitWidth: 800
    implicitHeight: 600

    LockScreenUi {
        id: ui
        anchors.fill: parent
        authenticator: root.greeterAuthenticator
        userName: root.greeterUserName
        wallpaper: root.greeterWallpaper
        notification: root.notification
        onQuitRequested: Qt.quit()
    }

    onClearPassword: ui.clearPassword()
}
