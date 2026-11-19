
import QtQuick

Item {
    id: root

    property string svgName: ""
    property color primaryColor: "white"
    property color secondaryColor: "black"

    implicitWidth: 24
    implicitHeight: 24

    Image {
        anchors.fill: parent

        source: root.svgName === ""
            ? ""
            : "image://svg/" + root.svgName
              + "?primary=" + encodeURIComponent(root.primaryColor.toString())
              + "&secondary=" + encodeURIComponent(root.secondaryColor.toString())

        fillMode: Image.PreserveAspectFit
        cache: false
        asynchronous: true
    }
}
