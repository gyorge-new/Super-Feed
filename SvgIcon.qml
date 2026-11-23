import QtQuick

Item {
    id: root

    property string svgName: ""
    property color primaryColor: "white"
    property color secondaryColor: "black"
    property color bgColor: "transparent"
    property int imgMargins: 0

    // 0 = nenhuma, 1 = primária, 2 = secundária, 3 = ambas
    property int isNone: 0

    implicitWidth: 24
    implicitHeight: 24

    Rectangle{
        anchors.fill: parent
        color: root.bgColor
        radius: 4
        Image {
            anchors.margins: root.imgMargins
            anchors.fill: parent

            source: root.svgName === ""
                ? ""
                : "image://svg/" + root.svgName
                + "?primary=" + encodeURIComponent(
                        root.isNone & 1 ? "none" : root.primaryColor.toString()
                    )
                + "&secondary=" + encodeURIComponent(
                        root.isNone & 2 ? "none" : root.secondaryColor.toString()
                    )

            fillMode: Image.PreserveAspectFit
            cache: false
            asynchronous: true
        }
    }
}