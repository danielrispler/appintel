// Personal-data flow query for AppIntel's Joern experiment (issue #45).
// Throwaway prototype: deliberately simple source and sink definitions, the kind a
// rules pack would really maintain, per language. Not product code.
//
// usage:
//   joern -J-Xmx16g --script flows.sc --param cpgFile=<cpg.bin> --param outFile=<out.jsonl> \
//         --param lang=<js|go|csharp|ruby> [--param depth=4] [--param sourceSet=request|name|all]
//
// Output: one JSON object per reported flow (JSON Lines), plus a timing line on stdout.

import io.joern.dataflowengineoss.language.*
import io.joern.dataflowengineoss.queryengine.{EngineConfig, EngineContext}
import io.joern.dataflowengineoss.DefaultSemantics
import io.shiftleft.codepropertygraph.generated.nodes.*
import io.shiftleft.semanticcpg.language.*
import java.nio.file.{Files, Paths}

// Personal-data-looking names (privado-style name heuristic; an observation, not a classification).
val PdName = "(?i).*(email|e_mail|address|street|zip|city|phone|card|cvv|password|passwd|username|user_?id|userid|enduser|ip_?addr|lastloginip|birth|ssn|fullname|name_?on).*"

def esc(s: String): String =
  s.flatMap {
    case '"'  => "\\\""
    case '\\' => "\\\\"
    case '\n' => "\\n"
    case '\r' => "\\r"
    case '\t' => "\\t"
    case c if c < ' ' => f"\\u${c.toInt}%04x"
    case c => c.toString
  }

// Some frontends (csharpsrc) emit nodes with no enclosing METHOD, so .method can be null.
def fileOf(n: StoredNode): String = n match {
  case c: CfgNode => scala.util.Try(c.method.filename).getOrElse("<no-method>")
  case _ => "<unknown>"
}
def lineOf(n: StoredNode): Int = n match {
  case c: CfgNode => c.lineNumber.getOrElse(-1)
  case _ => -1
}
def methodOf(n: StoredNode): String = n match {
  case c: CfgNode => scala.util.Try(c.method.fullName).getOrElse("<no-method>")
  case _ => ""
}
def codeOf(n: StoredNode): String = n match {
  case c: CfgNode => c.code.take(160)
  case _ => ""
}

// Arguments of a call, excluding the receiver (argument index 0) where the frontend models one.
def args(calls: Iterator[Call]): Iterator[Expression] = calls.argument.filter(_.argumentIndex >= 1)

@main def exec(cpgFile: String, outFile: String, lang: String, depth: Int = 4, sourceSet: String = "all") = {
  val t0 = System.nanoTime()
  importCpg(cpgFile)
  val t1 = System.nanoTime()

  implicit val ctx: EngineContext = EngineContext(DefaultSemantics(), EngineConfig(maxCallDepth = depth))

  // ---------- sources ----------
  // "request": framework request objects (handler parameters and the fields read from them).
  // "name": any identifier or field whose name looks like personal data.
  def requestSources: Iterator[CfgNode] = lang match {
    case "js" =>
      cpg.method.parameter.name("req|request|call").iterator ++
        cpg.fieldAccess.where(_.argument(1).isIdentifier.name("req|request|call"))
          .where(_.argument(2).isFieldIdentifier.canonicalName("body|query|headers|params|cookies|request|creditCard")).iterator ++
        cpg.call.name("from|get").where(_.receiver.code(".*authenticatedUsers")).iterator ++
        cpg.call.code(".*getEntry\\(.*").iterator
    case "go" =>
      // gRPC handler parameters: *pb.XxxRequest
      cpg.method.parameter.typeFullName(".*Request").iterator
    case "csharp" =>
      cpg.call.name("Consume|ParseFrom").iterator ++ cpg.method.parameter.name("message").iterator
    case "ruby" =>
      cpg.call.name("read").where(_.receiver.code(".*request\\.body.*")).iterator ++
        cpg.call.name("parse").where(_.receiver.code(".*JSON.*")).iterator ++
        cpg.identifier.name("params").iterator
    case other => sys.error(s"unknown lang $other")
  }
  def nameSources: Iterator[CfgNode] =
    cpg.identifier.name(PdName).iterator ++ cpg.fieldAccess.where(_.argument(2).isFieldIdentifier.canonicalName(PdName)).iterator

  val sources: List[CfgNode] = (sourceSet match {
    case "request" => requestSources
    case "name"    => nameSources
    case _         => requestSources ++ nameSources
  }).dedup.l

  // ---------- sinks, by category ----------
  val sinks: Map[String, List[Expression]] = lang match {
    case "js" => Map(
      "log"       -> args(cpg.call.code("(logger|console|log)\\.(info|warn|error|debug|log|trace)\\(.*")).l,
      "db"        -> args(cpg.call.name("query|create|update|insert|upsert|bulkCreate|findOrCreate|save|increment|decrement")).l,
      "outbound"  -> args(cpg.call.name("fetch|streamText|generateText|post|request|axios")).l,
      "telemetry" -> args(cpg.call.name("setAttribute|setAttributes|addEvent|setStatus")).l
    )
    case "go" => Map(
      "log"       -> args(cpg.call.name("LogAttrs|Info|InfoContext|Warn|WarnContext|Error|ErrorContext|Debug|DebugContext|Printf|Println")).l,
      "telemetry" -> args(cpg.call.name("SetAttributes|AddEvent|SetStatus")).l,
      "outbound"  -> (args(cpg.call.name("NewRequest|NewRequestWithContext|Do|Post")) ++
                      args(cpg.call.methodFullName(".*ServiceClient.*"))).l,
      "queue"     -> args(cpg.call.name("ByteEncoder|StringEncoder|SendMessage")).l
    )
    case "csharp" => Map(
      "log"       -> args(cpg.call.methodFullName(".*\\bLog\\..*|.*ILogger.*|.*Console\\.Write.*")).l,
      "db"        -> args(cpg.call.name("Add|AddRange|Update|ExecuteSqlRaw|ExecuteSqlInterpolated")).l
    )
    case "ruby" => Map(
      "log"       -> args(cpg.call.name("on_emit|puts|info|warn|error")).l,
      "outbound"  -> args(cpg.call.name("mail|deliver")).l,
      "telemetry" -> args(cpg.call.name("add_attributes|set_attribute")).l
    )
    case other => sys.error(s"unknown lang $other")
  }

  val out = new StringBuilder
  var total = 0
  val timings = scala.collection.mutable.ListBuffer[String]()
  for ((cat, sinkNodes) <- sinks) {
    val q0 = System.nanoTime()
    val flows = sinkNodes.reachableByFlows(sources).l
    val q1 = System.nanoTime()
    timings += f"$cat sinks=${sinkNodes.size} flows=${flows.size} ms=${(q1 - q0) / 1e6}%.0f"
    for (p <- flows) {
      val els = p.elements.map { e =>
        s"""{"file":"${esc(fileOf(e))}","line":${lineOf(e)},"method":"${esc(methodOf(e))}","code":"${esc(codeOf(e))}"}"""
      }
      out ++= s"""{"lang":"$lang","sourceSet":"$sourceSet","depth":$depth,"sinkCategory":"$cat","elements":[${els.mkString(",")}]}\n"""
      total += 1
    }
  }
  val t2 = System.nanoTime()
  Files.writeString(Paths.get(outFile), out.toString)
  println(f"TIMING load_ms=${(t1 - t0) / 1e6}%.0f query_ms=${(t2 - t1) / 1e6}%.0f sources=${sources.size} flows=$total")
  timings.foreach(t => println("TIMING " + t))
}
