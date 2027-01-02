// The floating pill: what ZERO is doing, what it heard and what it did.
// Nothing moves unless ZERO is listening or thinking.
import QtQuick
import QtQuick.Window

Window {
    id: pill

    property string kind: "result"
    property string message: ""
    property int beat: 0
    readonly property var titles: ({
        "listening": "LISTENING", "thinking": "ONE MOMENT", "result": "ZERO",
        "ask": "CONFIRM?", "error": "PROBLEM"
    })

    flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
           | Qt.WindowDoesNotAcceptFocus | Qt.X11BypassWindowManagerHint
    color: "transparent"
    width: 460
    height: Math.max(76, body.implicitHeight + 32)
    x: Screen.virtualX + (Screen.width - width) / 2
    y: Screen.virtualY + Screen.height - height - 72
    visible: false

    // Called by ZERO for each message; a time of 0 stays until the next.
    function present(newKind, time, text) {
        kind = newKind
        if (newKind !== "thinking" || message === "")
            message = text.split("\u2028").join("\n")
        if (newKind === "listening")
            message = ""
        visible = true
        raise()
        away.interval = time > 0 ? time : 65000
        away.restart()
    }

    Timer { id: away; onTriggered: { pill.visible = false; pill.message = "" } }
    Timer {
        interval: 180
        repeat: true
        running: pill.visible && (pill.kind === "listening" || pill.kind === "thinking")
        onTriggered: pill.beat += 1
    }

    Rectangle {
        anchors.fill: parent
        radius: 20
        color: "#0b0b0b"
        border.color: pill.kind === "ask" || pill.kind === "error" ? "#d71921" : "#2a2a2a"

        MouseArea { anchors.fill: parent; onClicked: pill.visible = false }

        // Five dots: they ripple while listening and run while thinking.
        Row {
            id: dots
            anchors { left: parent.left; leftMargin: 20; verticalCenter: parent.verticalCenter }
            spacing: 4
            Repeater {
                model: 5
                Rectangle {
                    required property int index
                    readonly property int step: (pill.beat + index) % 5
                    width: 6
                    height: pill.kind === "listening" ? [6, 14, 24, 14, 6][step] : 6
                    radius: 3
                    anchors.verticalCenter: parent.verticalCenter
                    color: pill.kind === "thinking"
                           ? (pill.beat % 5 === index ? "#dedede" : "#454545")
                           : "#d71921"
                }
            }
        }

        Column {
            id: body
            anchors {
                left: dots.right; leftMargin: 20
                right: parent.right; rightMargin: 20
                verticalCenter: parent.verticalCenter
            }
            spacing: 8
            DotText { text: pill.titles[pill.kind] || "ZERO"; pitch: 2.5 }
            Text {
                width: parent.width
                visible: text !== ""
                text: pill.message
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 4
                elide: Text.ElideRight
                color: "#dedede"
                font.family: "Inter"
                font.pixelSize: 14
            }
        }
    }
}
