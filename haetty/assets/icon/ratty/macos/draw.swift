import CoreGraphics
import Foundation
import ImageIO
func c(_ h: UInt32) -> CGColor { CGColor(srgbRed: CGFloat(h>>16&255)/255, green: CGFloat(h>>8&255)/255, blue: CGFloat(h&255)/255, alpha: 1) }
let out = CommandLine.arguments[1]
for (name, px) in [("16x16",16),("16x16@2x",32),("32x32",32),("32x32@2x",64),("128x128",128),("128x128@2x",256),("256x256",256),("256x256@2x",512),("512x512",512),("512x512@2x",1024)] {
  let g = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
  let k = CGFloat(px)/1024
  g.translateBy(x: 0, y: CGFloat(px)); g.scaleBy(x: k, y: -k)
  let box = CGRect(x: 100, y: 100, width: 824, height: 824)
  g.addPath(CGPath(roundedRect: box, cornerWidth: 185, cornerHeight: 185, transform: nil)); g.clip()
  g.setFillColor(c(0x000000)); g.fill(box)
  g.setFillColor(c(0x2C2C30)); g.fill(CGRect(x: 100, y: 100, width: 824, height: 120))
  g.setStrokeColor(c(0xC8531F)); g.setLineWidth(13); g.setLineCap(.round); g.setLineJoin(.miter); g.setMiterLimit(8)
  g.addLines(between: [CGPoint(x: 626, y: 204), CGPoint(x: 650, y: 140), CGPoint(x: 674, y: 204), CGPoint(x: 752, y: 204), CGPoint(x: 776, y: 140), CGPoint(x: 800, y: 204)]); g.strokePath()
  g.setStrokeColor(c(0xF0F0F2)); g.setLineWidth(64); g.setLineCap(.round); g.setLineJoin(.round)
  g.addLines(between: [CGPoint(x: 261, y: 416), CGPoint(x: 425, y: 545), CGPoint(x: 261, y: 674)]); g.strokePath()
  g.setFillColor(c(0x909096)); g.addPath(CGPath(roundedRect: CGRect(x: 486, y: 622, width: 206, height: 52), cornerWidth: 8, cornerHeight: 8, transform: nil)); g.fillPath()
  g.setStrokeColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 0.15)); g.setLineWidth(8); g.addPath(CGPath(roundedRect: box, cornerWidth: 185, cornerHeight: 185, transform: nil)); g.strokePath()
  let d = CGImageDestinationCreateWithURL(URL(fileURLWithPath: "\(out)/icon_\(name).png") as CFURL, "public.png" as CFString, 1, nil)!
  CGImageDestinationAddImage(d, g.makeImage()!, nil); CGImageDestinationFinalize(d)
}
