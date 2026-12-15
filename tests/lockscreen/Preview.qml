// Renders zee's lock screen (plasma/session/shell) offscreen with a stand-in
// authenticator, one PNG per state. Run by tests/lockscreen/preview.
//   qml Preview.qml -- OUT_DIR
import QtQuick
import QtQuick.Window
import "lockscreen"

Window {
    id: window
    width: 1280
    height: 800
    visible: true
    color: "black"

    // What kscreenlocker's PamAuthenticators offers the QML (6.8).
    QtObject {
        id: fakeAuthenticator
        property bool busy: false
        property bool unlocked: false
        property bool hadPrompt: true
        property string prompt
        property string promptForSecret
        property string infoMessage
        property string errorMessage
        signal failed(int kind)
        signal succeeded()
        function startAuthenticating() {}
        function stopAuthenticating() {}
        function respond(response) { busy = true }
        function cancel() {}
    }

    // The greeter's wallpaper plugin hands over an item; an image stands in.
    Image {
        id: wallpaperImage
        source: Qt.resolvedUrl("wallpaper.png")
        fillMode: Image.PreserveAspectCrop
    }

    LockScreenUi {
        id: ui
        anchors.fill: parent
        authenticator: fakeAuthenticator
        userName: "Ada Lovelace"
    }

    readonly property string out: Qt.application.arguments[Qt.application.arguments.length - 1]
    property var steps: [
        ["1-idle", () => {}],
        ["2-typed", () => { typeInto("hunter2") }],
        ["3-busy", () => { fakeAuthenticator.respond("x") }],
        ["4-failed", () => { fakeAuthenticator.busy = false; fakeAuthenticator.failed(0) }],
        ["5-no-password", () => { fakeAuthenticator.hadPrompt = false; fakeAuthenticator.succeeded() }],
        ["6-wallpaper", () => { ui.wallpaper = wallpaperImage; console.log("preview: wallpaper status=" + wallpaperImage.status + " size=" + wallpaperImage.width + "x" + wallpaperImage.height + " parent=" + wallpaperImage.parent) }],
    ]
    property int step: 0

    function typeInto(text) {
        const input = findInput(ui)
        input.text = text
    }
    function findInput(item) {
        if (item.echoMode !== undefined && item.passwordCharacter !== undefined) return item
        for (let i = 0; i < item.children.length; i++) {
            const found = findInput(item.children[i])
            if (found) return found
        }
        return null
    }

    Timer {
        interval: 400  // let animations (the failure shake) settle
        running: true
        repeat: true
        onTriggered: {
            if (window.step >= window.steps.length) {
                Qt.exit(0)
                return
            }
            const [name, action] = window.steps[window.step]
            action()
            window.step++
            settle.name = name
            settle.restart()
        }
    }
    Timer {
        id: settle
        property string name
        interval: 300
        onTriggered: window.contentItem.grabToImage(result => {
            result.saveToFile(window.out + "/" + name + ".png")
            console.log("preview: " + name)
        })
    }
}
