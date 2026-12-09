// Targeted mode: verify each labelled flow as a hypothesis ("does the value at source
// file:line reach the argument at sink file:line?"). This is the on-demand shape the product
// would use when an AI or a rule proposes a flow and Joern is asked to confirm it.
//
// usage: joern --script verify.sc --param cpgFile=<cpg.bin> --param labels=<labelled-flows.tsv>
//              --param cpgName=<name> --param outFile=<out.jsonl> [--param depth=4]

import io.joern.dataflowengineoss.language.*
import io.joern.dataflowengineoss.queryengine.{EngineConfig, EngineContext}
import io.joern.dataflowengineoss.DefaultSemantics
import io.shiftleft.codepropertygraph.generated.nodes.*
import io.shiftleft.semanticcpg.language.*
import java.nio.file.{Files, Paths}
import scala.jdk.CollectionConverters.*

def esc(s: String): String = s.flatMap {
  case '"' => "\\\""; case '\\' => "\\\\"; case '\n' => "\\n"; case '\r' => "\\r"; case '\t' => "\\t"
  case c if c < ' ' => f"\\u${c.toInt}%04x"; case c => c.toString
}
def range(s: String): (Int, Int) = s.split("-") match {
  case Array(a) => (a.toInt, a.toInt); case Array(a, b) => (a.toInt, b.toInt)
}

// lineOffset is added to CPG line numbers before comparing with 1-based file lines
// (csharpsrc2cpg at v4.0.705 emits 0-based lines, so it needs 1).
@main def exec(cpgFile: String, labels: String, cpgName: String, outFile: String, depth: Int = 4, lineOffset: Int = 0) = {
  importCpg(cpgFile)
  implicit val ctx: EngineContext = EngineContext(DefaultSemantics(), EngineConfig(maxCallDepth = depth))
  val lines = Files.readAllLines(Paths.get(labels)).asScala.toList
  val head = lines.head.split("\t").toList
  val rows = lines.tail.filter(_.nonEmpty).map(l => head.zip(l.split("\t", -1)).toMap).filter(_("cpg") == cpgName)
  val out = new StringBuilder
  for (r <- rows if r("source_code") != "-") {
    val (s0, s1) = range(r("source_lines")) match { case (a, b) => (a - lineOffset, b - lineOffset) }
    val (k0, k1) = range(r("sink_lines")) match { case (a, b) => (a - lineOffset, b - lineOffset) }
    val srcRe = r("source_code").r; val snkRe = r("sink_code").r
    val t0 = System.nanoTime()
    val sources = cpg.method.filter(_.filename == r("source_file")).ast.collect { case n: CfgNode => n }
      .filter(n => n.lineNumber.exists(l => l >= s0 && l <= s1))
      .filter(n => srcRe.findFirstIn(n.code).isDefined).l
    // Some frontends (csharpsrc) emit calls with no enclosing METHOD (e.g. attribute arguments): guard.
    val sinks = cpg.call.filter(c => scala.util.Try(c.method.filename).toOption.contains(r("sink_file"))).argument
      .filter(a => a.lineNumber.exists(l => l >= k0 && l <= k1))
      .filter(a => snkRe.findFirstIn(a.code).isDefined).l
    val flows = if (sources.isEmpty || sinks.isEmpty) Nil else sinks.reachableByFlows(sources).l
    val ms = (System.nanoTime() - t0) / 1e6
    val best = flows.sortBy(_.elements.size).headOption
    val pathJson = best.map(_.elements.map { e =>
      val c = e.asInstanceOf[CfgNode]
      s"""{"file":"${esc(scala.util.Try(c.method.filename).getOrElse("<no-method>"))}","line":${c.lineNumber.map(_ + lineOffset).getOrElse(-1)},"col":${c.columnNumber.getOrElse(-1)},"code":"${esc(c.code.take(120))}"}"""
    }.mkString("[", ",", "]")).getOrElse("[]")
    out ++= s"""{"id":"${r("id")}","depth":$depth,"sources":${sources.size},"sinks":${sinks.size},"flows":${flows.size},"ms":${ms.toLong},"path":$pathJson}\n"""
    println(f"VERIFY ${r("id")}%-4s ${if (flows.nonEmpty) "FOUND " else "missed"} sources=${sources.size} sinks=${sinks.size} flows=${flows.size} ms=$ms%.0f")
  }
  Files.writeString(Paths.get(outFile), out.toString)
}
